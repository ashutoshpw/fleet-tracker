/*
 * Fleet golden-output dumper for the decoder fixture harness.
 *
 * Copied into a Traccar v6.18.1 checkout as src/test/java/org/traccar/FleetGoldenDumpTest.java
 * by .github/workflows/fixtures.yml and run with Gradle:
 *
 *   FLEET_FIXTURES_DIR=.../harness/fixtures/protocols FLEET_GOLDEN_OUT=.../golden-out \
 *     ./gradlew test --tests org.traccar.FleetGoldenDumpTest --no-daemon
 *
 * For every fixture case it builds the same input ProtocolTest would, runs it through the same
 * handler the same way (decoder.decode(null, null, msg) or an EmbeddedChannel), and writes what
 * Traccar actually produced: full Position objects serialized with Traccar's own API ObjectMapper
 * (MainModule.provideObjectMapper), frames and encoded messages as hex/text.
 *
 * It lives in package org.traccar so it can call the protected decode() and BaseTest.inject()
 * exactly like ProtocolTest does. Licensed like the rest of Fleet's harness; it links against
 * Traccar (Apache-2.0) only at test time.
 */
package org.traccar;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.SerializationFeature;
import com.fasterxml.jackson.databind.node.ArrayNode;
import com.fasterxml.jackson.databind.node.JsonNodeFactory;
import com.fasterxml.jackson.databind.node.ObjectNode;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.ByteBufUtil;
import io.netty.buffer.Unpooled;
import io.netty.channel.ChannelHandler;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.http.DefaultFullHttpRequest;
import io.netty.handler.codec.http.DefaultFullHttpResponse;
import io.netty.handler.codec.http.DefaultHttpHeaders;
import io.netty.handler.codec.http.HttpHeaders;
import io.netty.handler.codec.http.HttpMethod;
import io.netty.handler.codec.http.HttpResponseStatus;
import io.netty.handler.codec.http.HttpVersion;
import io.netty.handler.codec.mqtt.MqttMessageBuilders;
import io.netty.handler.codec.mqtt.MqttQoS;
import org.junit.jupiter.api.Test;
import org.traccar.helper.DataConverter;
import org.traccar.model.Command;
import org.traccar.model.Position;

import java.io.File;
import java.lang.reflect.Constructor;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.LocalTime;
import java.time.ZoneId;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Date;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

import static org.junit.jupiter.api.Assumptions.assumeTrue;

public class FleetGoldenDumpTest extends BaseTest {

    private static final String SOURCE = "traccar v6.18.1, Apache-2.0";

    /** Placeholder for values that change between two runs (current time, random ids). */
    private static final String VOLATILE = "<volatile>";

    /** Placeholder for ISO dates within 36 hours of the run (decoders that fill in today's date). */
    private static final String NOW_RELATIVE = "<now-relative>";

    private final ObjectMapper mapper = MainModule.provideObjectMapper()
            .copy()
            .enable(SerializationFeature.ORDER_MAP_ENTRIES_BY_KEYS);

    private final JsonNodeFactory nodes = JsonNodeFactory.instance;

    /** One handler instance (decoder) or channel (frame decoder / encoder pipeline) shared by a fixture session. */
    private static final class Session {
        private Object target;
        private final List<Object> handlers = new ArrayList<>();
        private int configApplied;
        private int stubsApplied;
        private final Map<String, Object> mocks = new HashMap<>();
    }

    /** Thrown for fixture features this dumper doesn't reproduce; the case is reported as skipped. */
    private static final class Unsupported extends Exception {
        Unsupported(String message) {
            super(message);
        }
    }

    @Test
    public void dump() throws Exception {
        String fixturesDir = System.getenv("FLEET_FIXTURES_DIR");
        String outDir = System.getenv("FLEET_GOLDEN_OUT");
        assumeTrue(fixturesDir != null && outDir != null, "FLEET_FIXTURES_DIR / FLEET_GOLDEN_OUT not set");

        File[] files = new File(fixturesDir).listFiles((dir, name) -> name.endsWith(".json"));
        if (files == null) {
            throw new IllegalStateException("no fixtures in " + fixturesDir);
        }
        Arrays.sort(files);
        new File(outDir).mkdirs();

        // Two full passes; anything that differs between them is time- or randomness-dependent.
        Map<String, ArrayNode> first = new TreeMap<>();
        for (File file : files) {
            first.put(file.getName(), runFile(mapper.readTree(file)));
        }
        Thread.sleep(1500);
        int total = 0;
        int errors = 0;
        int skipped = 0;
        for (File file : files) {
            JsonNode doc = mapper.readTree(file);
            ArrayNode second = runFile(doc);
            ArrayNode merged = nodes.arrayNode();
            for (int i = 0; i < second.size(); i++) {
                JsonNode result = markVolatile(first.get(file.getName()).get(i), second.get(i));
                merged.add(result);
                total++;
                if (result.has("error")) {
                    errors++;
                }
                if (result.has("skipped")) {
                    skipped++;
                }
            }
            ObjectNode out = nodes.objectNode();
            out.put("source", SOURCE);
            out.put("protocol", doc.get("protocol").asText());
            out.put("generator", "harness/fixtures/golden/java/org/traccar/FleetGoldenDumpTest.java");
            out.set("cases", merged);
            Files.writeString(new File(outDir, file.getName()).toPath(),
                    mapper.writerWithDefaultPrettyPrinter().writeValueAsString(out) + "\n");
        }
        System.out.printf("golden: %d cases, %d errors, %d skipped%n", total, errors, skipped);
    }

    // ------------------------------------------------------------------ running

    private ArrayNode runFile(JsonNode doc) {
        ArrayNode results = nodes.arrayNode();
        Map<String, Session> sessions = new HashMap<>();
        for (JsonNode c : doc.get("cases")) {
            ObjectNode result = nodes.objectNode();
            result.put("index", c.get("index").asInt());
            result.put("session", c.get("handler").get("session").asText());
            result.put("step", c.get("handler").get("step").asInt());
            if (c.path("test").path("disabled").asBoolean(false)) {
                result.put("disabled", true);
            }
            try {
                if (c.has("unparsed")) {
                    throw new Unsupported("case has unparsed parts");
                }
                result.set("result", runCase(c, sessions));
            } catch (Unsupported e) {
                result.put("skipped", e.getMessage());
            } catch (Throwable e) {
                Throwable cause = e instanceof InvocationTargetException ite && ite.getCause() != null ? ite.getCause() : e;
                ObjectNode error = nodes.objectNode();
                error.put("class", cause.getClass().getName());
                error.put("message", String.valueOf(cause.getMessage()));
                result.set("error", error);
            }
            results.add(result);
        }
        for (Session session : sessions.values()) {
            if (session.target instanceof EmbeddedChannel channel) {
                channel.finishAndReleaseAll();
            }
        }
        return results;
    }

    private JsonNode runCase(JsonNode c, Map<String, Session> sessions) throws Exception {
        String kind = c.get("kind").asText();
        String id = c.get("handler").get("session").asText();
        Session session = sessions.get(id);
        if (session == null) {
            session = new Session();
            if (kind.equals("decoder")) {
                session.target = createHandler(c.get("handler"));
                session.handlers.add(session.target);
            } else {
                session.target = createChannel(c, session);
            }
            sessions.put(id, session);
        }
        applyStubs(session, c);
        applyConfig(session, c);
        switch (kind) {
            case "decoder": {
                BaseProtocolDecoder decoder = (BaseProtocolDecoder) session.target;
                Object input = buildInput(c.get("input"));
                Object decoded = decoder.decode(null, null, input);
                ObjectNode out = nodes.objectNode();
                ArrayNode positions = out.putArray("positions");
                if (decoded instanceof Position position) {
                    positions.add(positionJson(position));
                } else if (decoded instanceof List<?> list) {
                    for (Object item : list) {
                        positions.add(item instanceof Position p ? positionJson(p) : nodes.textNode("non-position: " + item));
                    }
                } else if (decoded != null) {
                    out.put("other", decoded.getClass().getName());
                }
                return out;
            }
            case "frame":
            case "encoder":
            case "frameEncoder": {
                EmbeddedChannel channel = (EmbeddedChannel) session.target;
                ObjectNode out = nodes.objectNode();
                if (kind.equals("frame")) {
                    channel.writeInbound(buildInput(c.get("input")));
                    ArrayNode frames = out.putArray("frames");
                    Object frame;
                    while ((frame = channel.readInbound()) != null) {
                        frames.add(messageJson(frame));
                    }
                } else if (kind.equals("encoder")) {
                    channel.writeOutbound(new NetworkMessage(buildCommand(c.get("input").get("command")), null));
                    ArrayNode messages = out.putArray("messages");
                    Object message;
                    while ((message = channel.readOutbound()) != null) {
                        messages.add(messageJson(message instanceof NetworkMessage nm ? nm.getMessage() : message));
                    }
                } else {
                    channel.writeOutbound(buildInput(c.get("input")));
                    ArrayNode frames = out.putArray("frames");
                    Object frame;
                    while ((frame = channel.readOutbound()) != null) {
                        frames.add(messageJson(frame));
                    }
                }
                return out;
            }
            default:
                throw new Unsupported("kind " + kind);
        }
    }

    private EmbeddedChannel createChannel(JsonNode c, Session session) throws Exception {
        List<ChannelHandler> handlers = new ArrayList<>();
        JsonNode pipeline = c.has("pipeline") ? c.get("pipeline") : nodes.arrayNode().add(c.get("handler"));
        for (JsonNode h : pipeline) {
            Object handler = h.path("mock").asBoolean(false) ? mock(session, h.get("class").asText()) : createHandler(h);
            session.handlers.add(handler);
            handlers.add((ChannelHandler) handler);
        }
        return new EmbeddedChannel(handlers.toArray(new ChannelHandler[0]));
    }

    private Class<?> handlerClass(String name) throws ClassNotFoundException {
        for (String pkg : new String[] {"org.traccar.protocol.", "org.traccar.", "io.netty.handler.codec."}) {
            try {
                return Class.forName(pkg + name);
            } catch (ClassNotFoundException ignored) {
                // try the next package
            }
        }
        throw new ClassNotFoundException(name);
    }

    private Object createHandler(JsonNode h) throws Exception {
        Class<?> type = handlerClass(h.get("class").asText());
        JsonNode args = h.get("args");
        Object instance = null;
        Exception last = null;
        for (Constructor<?> constructor : type.getConstructors()) {
            if (constructor.getParameterCount() != args.size()) {
                continue;
            }
            try {
                Object[] values = new Object[args.size()];
                for (int i = 0; i < values.length; i++) {
                    values[i] = convert(args.get(i), constructor.getParameterTypes()[i]);
                }
                instance = constructor.newInstance(values);
                break;
            } catch (IllegalArgumentException | Unsupported e) {
                last = e;
            }
        }
        if (instance == null) {
            throw new Unsupported("no matching constructor for " + type.getSimpleName() + (last != null ? ": " + last.getMessage() : ""));
        }
        if (h.path("injected").asBoolean(false)) {
            if (instance instanceof BaseProtocolDecoder decoder) {
                inject(decoder);
            } else if (instance instanceof BaseFrameDecoder decoder) {
                inject(decoder);
            } else if (instance instanceof BaseProtocolEncoder encoder) {
                inject(encoder);
            }
        }
        return instance;
    }

    /**
     * Applies the config calls made since the previous step of this session, in order, the way the
     * test called them between verify calls. In a pipeline each call goes to the first handler that
     * declares the method.
     */
    private void applyConfig(Session session, JsonNode c) throws Exception {
        JsonNode config = c.path("config");
        for (int k = session.configApplied; k < config.size(); k++) {
            JsonNode call = config.get(k);
            String name = call.get("method").asText();
            int count = call.get("args").size();
            String handlerClass = call.path("handler").asText(null);
            Object target = null;
            Method method = null;
            for (Object handler : session.handlers) {
                if (handlerClass != null && !handler.getClass().getSimpleName().equals(handlerClass)) {
                    continue;
                }
                method = findMethod(handler.getClass(), name, count);
                if (method != null) {
                    target = handler;
                    break;
                }
            }
            if (method == null) {
                throw new Unsupported("no method " + name + "/" + count + " on the session's handlers");
            }
            Object[] values = new Object[count];
            for (int i = 0; i < count; i++) {
                JsonNode arg = call.get("args").get(i);
                values[i] = arg.has("mock") ? mock(session, arg.get("mock").asText()) : convert(arg, method.getParameterTypes()[i]);
            }
            method.setAccessible(true);
            method.invoke(target, values);
        }
        session.configApplied = config.size();
    }

    private Class<?> mockClass(String name) throws ClassNotFoundException {
        for (String pkg : new String[] {"org.traccar.protocol.", "org.traccar.database.", "org.traccar.", "org.traccar.model."}) {
            try {
                return Class.forName(pkg + name);
            } catch (ClassNotFoundException ignored) {
                // try the next package
            }
        }
        throw new ClassNotFoundException(name);
    }

    /** One Mockito mock per class per session, shared by the pipeline, config arguments and stubs. */
    private Object mock(Session session, String name) throws ClassNotFoundException {
        Object existing = session.mocks.get(name);
        if (existing == null) {
            existing = org.mockito.Mockito.mock(mockClass(name));
            session.mocks.put(name, existing);
        }
        return existing;
    }

    /** Re-creates when(target.method(args)).thenReturn(value) stubs added since the previous step. */
    private void applyStubs(Session session, JsonNode c) throws Exception {
        JsonNode stubs = c.path("stubs");
        for (int k = session.stubsApplied; k < stubs.size(); k++) {
            JsonNode stub = stubs.get(k);
            String targetName = stub.get("target").asText();
            Object target;
            if (targetName.startsWith("mock:")) {
                target = mock(session, targetName.substring(5));
            } else if (targetName.equals("device")) {
                BaseProtocolEncoder encoder = null;
                for (Object handler : session.handlers) {
                    if (handler instanceof BaseProtocolEncoder e) {
                        encoder = e;
                    }
                }
                if (encoder == null) {
                    throw new Unsupported("device stub without an encoder");
                }
                Method getCacheManager = findMethod(encoder.getClass(), "getCacheManager", 0);
                getCacheManager.setAccessible(true);
                target = ((org.traccar.session.cache.CacheManager) getCacheManager.invoke(encoder))
                        .getObject(org.traccar.model.Device.class, 1);
            } else {
                throw new Unsupported("stub target " + targetName);
            }
            JsonNode args = stub.get("args");
            Method method = findMethod(target.getClass(), stub.get("method").asText(), args.size());
            if (method == null) {
                throw new Unsupported("no method " + stub.get("method").asText() + " to stub");
            }
            Object[] values = new Object[args.size()];
            for (int i = 0; i < values.length; i++) {
                JsonNode arg = args.get(i);
                values[i] = arg.has("matcher") ? matcher(arg.get("matcher").asText()) : convert(arg, method.getParameterTypes()[i]);
            }
            method.setAccessible(true);
            Object call = method.invoke(target, values);
            org.mockito.Mockito.when(call).thenReturn(convert(stub.get("returns"), method.getReturnType()));
        }
        session.stubsApplied = stubs.size();
    }

    private Object matcher(String name) throws Unsupported {
        return switch (name) {
            case "any" -> org.mockito.ArgumentMatchers.any();
            case "anyLong" -> org.mockito.ArgumentMatchers.anyLong();
            case "anyInt" -> org.mockito.ArgumentMatchers.anyInt();
            case "anyString" -> org.mockito.ArgumentMatchers.anyString();
            default -> throw new Unsupported("matcher " + name);
        };
    }

    private Method findMethod(Class<?> type, String name, int count) {
        for (Class<?> t = type; t != null; t = t.getSuperclass()) {
            for (Method m : t.getDeclaredMethods()) {
                if (m.getName().equals(name) && m.getParameterCount() == count) {
                    return m;
                }
            }
        }
        return null;
    }

    // ------------------------------------------------------------------ values

    private Object convert(JsonNode arg, Class<?> target) throws Unsupported {
        if (arg.has("raw")) {
            throw new Unsupported("unevaluated argument " + arg.get("raw").asText());
        }
        if (arg.has("mock")) {
            throw new Unsupported("mock argument " + arg.get("mock").asText());
        }
        if (arg.has("constant")) {
            String[] parts = arg.get("constant").asText().split("\\.");
            Class<?> owner = switch (parts[0]) {
                case "ByteOrder" -> java.nio.ByteOrder.class;
                case "HttpMethod" -> HttpMethod.class;
                case "HttpVersion" -> HttpVersion.class;
                case "MqttQoS" -> MqttQoS.class;
                case "StandardCharsets" -> StandardCharsets.class;
                case "TimeUnit" -> java.util.concurrent.TimeUnit.class;
                default -> throw new Unsupported("constant " + arg.get("constant").asText());
            };
            try {
                return owner.getField(parts[1]).get(null);
            } catch (ReflectiveOperationException e) {
                throw new Unsupported("constant " + arg.get("constant").asText());
            }
        }
        if (arg.has("localDateTime")) {
            JsonNode d = arg.get("localDateTime");
            LocalDate date = d.get("date").asText().equals("today") ? LocalDate.now() : LocalDate.parse(d.get("date").asText());
            LocalTime time = LocalTime.parse(d.get("time").asText());
            return Date.from(LocalDateTime.of(date, time).atZone(ZoneId.systemDefault()).toInstant());
        }
        Object value = javaValue(arg);
        if (value == null) {
            if (target.isPrimitive()) {
                throw new IllegalArgumentException("null for primitive");
            }
            return null;
        }
        if (target.isInstance(value)) {
            return value;
        }
        if (value instanceof Number n) {
            if (target == int.class || target == Integer.class) {
                return n.intValue();
            } else if (target == long.class || target == Long.class) {
                return n.longValue();
            } else if (target == double.class || target == Double.class) {
                return n.doubleValue();
            } else if (target == float.class || target == Float.class) {
                return n.floatValue();
            } else if (target == short.class || target == Short.class) {
                return n.shortValue();
            } else if (target == byte.class || target == Byte.class) {
                return n.byteValue();
            }
        }
        if (value instanceof Boolean && target == boolean.class) {
            return value;
        }
        if (value instanceof Character && target == char.class) {
            return value;
        }
        throw new IllegalArgumentException("cannot convert " + arg + " to " + target.getName());
    }

    /** A fixture {type, value} pair as the boxed Java value it stands for. */
    private Object javaValue(JsonNode v) {
        JsonNode value = v.get("value");
        return switch (v.get("type").asText()) {
            case "null" -> null;
            case "string" -> value.asText();
            case "char" -> value.asText().charAt(0);
            case "boolean" -> value.asBoolean();
            case "byte" -> (byte) value.asInt();
            case "short" -> (short) value.asInt();
            case "int" -> value.asInt();
            case "long" -> value.isTextual() ? Long.parseLong(value.asText()) : value.asLong();
            case "float" -> value.isTextual() ? Float.parseFloat(value.asText()) : (float) value.asDouble();
            case "double" -> value.isTextual() ? Double.parseDouble(value.asText()) : value.asDouble();
            default -> throw new IllegalArgumentException("type " + v.get("type"));
        };
    }

    private Command buildCommand(JsonNode json) throws Unsupported {
        Command command = new Command();
        if (json.has("deviceId")) {
            command.setDeviceId(((Number) javaValue(json.get("deviceId"))).longValue());
        }
        if (json.has("type")) {
            command.setType((String) javaValue(json.get("type")));
        }
        for (JsonNode attribute : json.get("attributes")) {
            String key = attribute.get("key").asText();
            Object value = javaValue(attribute.get("value"));
            switch (value) {
                case null -> command.getAttributes().put(key, null);
                case Boolean b -> command.set(key, b);
                case Byte b -> command.set(key, b);
                case Short s -> command.set(key, s);
                case Integer i -> command.set(key, i);
                case Long l -> command.set(key, l);
                case Float f -> command.set(key, f);
                case Double d -> command.set(key, d);
                case String s -> command.set(key, s);
                default -> throw new Unsupported("command attribute type " + value.getClass());
            }
        }
        if (json.has("other")) {
            throw new Unsupported("command setters other than deviceId/type/set");
        }
        return command;
    }

    private Object buildInput(JsonNode input) throws Exception {
        switch (input.get("type").asText()) {
            case "binary":
                return Unpooled.wrappedBuffer(DataConverter.parseHex(input.get("hex").asText()));
            case "text":
                return input.get("text").asText();
            case "buffer":
                return Unpooled.copiedBuffer(input.get("text").asText(), StandardCharsets.ISO_8859_1);
            case "http": {
                HttpHeaders headers = new DefaultHttpHeaders();
                for (JsonNode header : input.get("headers")) {
                    headers.add(header.get(0).asText(), header.get(1).asText());
                }
                ByteBuf body = input.get("body").isNull() ? Unpooled.buffer() : (ByteBuf) buildInput(input.get("body"));
                return new DefaultFullHttpRequest(
                        HttpVersion.HTTP_1_1, HttpMethod.valueOf(input.get("method").asText()), input.get("url").asText(),
                        body, headers, new DefaultHttpHeaders());
            }
            case "httpResponse": {
                ByteBuf body = input.get("body").isNull() ? Unpooled.buffer() : (ByteBuf) buildInput(input.get("body"));
                return new DefaultFullHttpResponse(HttpVersion.HTTP_1_1, HttpResponseStatus.OK, body);
            }
            case "mqtt":
                return buildMqtt(input);
            default:
                throw new Unsupported("input type " + input.get("type").asText());
        }
    }

    private Object buildMqtt(JsonNode input) throws Exception {
        Object builder = switch (input.get("message").asText()) {
            case "connect" -> MqttMessageBuilders.connect();
            case "publish" -> MqttMessageBuilders.publish();
            case "subscribe" -> MqttMessageBuilders.subscribe();
            case "unsubscribe" -> MqttMessageBuilders.unsubscribe();
            default -> throw new Unsupported("mqtt " + input.get("message").asText());
        };
        Iterator<Map.Entry<String, JsonNode>> fields = input.get("fields").fields();
        while (fields.hasNext()) {
            Map.Entry<String, JsonNode> field = fields.next();
            Method method = findMethod(builder.getClass(), field.getKey(), 1);
            if (method == null) {
                throw new Unsupported("mqtt builder method " + field.getKey());
            }
            Class<?> param = method.getParameterTypes()[0];
            JsonNode value = field.getValue();
            Object arg;
            if (value.has("hex")) {
                arg = buildInput(value);
            } else if (param == MqttQoS.class) {
                arg = MqttQoS.valueOf(value.get("value").asText());
            } else {
                arg = convert(value, param);
            }
            method.setAccessible(true);
            builder = method.invoke(builder, arg);
        }
        Method build = builder.getClass().getMethod("build");
        return build.invoke(builder);
    }

    // ------------------------------------------------------------------ output

    private JsonNode messageJson(Object message) {
        ObjectNode out = nodes.objectNode();
        if (message instanceof ByteBuf buf) {
            out.put("hex", ByteBufUtil.hexDump(buf));
            buf.release();
        } else if (message instanceof String s) {
            out.put("text", s);
        } else {
            out.put("other", message.getClass().getName());
            out.put("string", String.valueOf(message));
        }
        return out;
    }

    private JsonNode positionJson(Position position) {
        ObjectNode json = mapper.valueToTree(position);
        json.remove("serverTime"); // always "now"
        json.put("outdated", position.getOutdated()); // @JsonIgnore in the API, but tests check it
        ObjectNode types = nodes.objectNode();
        for (Map.Entry<String, Object> e : new TreeMap<>(position.getAttributes()).entrySet()) {
            types.put(e.getKey(), e.getValue() == null ? "null" : e.getValue().getClass().getSimpleName());
        }
        json.set("attributeTypes", types);
        return json;
    }

    private JsonNode markVolatile(JsonNode a, JsonNode b) {
        if (a == null || b == null) {
            return b;
        }
        if (a.isObject() && b.isObject()) {
            ObjectNode out = nodes.objectNode();
            Iterator<Map.Entry<String, JsonNode>> fields = b.fields();
            while (fields.hasNext()) {
                Map.Entry<String, JsonNode> f = fields.next();
                out.set(f.getKey(), markVolatile(a.get(f.getKey()), f.getValue()));
            }
            return out;
        }
        if (a.isArray() && b.isArray() && a.size() == b.size()) {
            ArrayNode out = nodes.arrayNode();
            for (int i = 0; i < b.size(); i++) {
                out.add(markVolatile(a.get(i), b.get(i)));
            }
            return out;
        }
        if (!a.equals(b)) {
            return nodes.textNode(VOLATILE);
        }
        if (b.isTextual() && isNearNow(b.asText())) {
            return nodes.textNode(NOW_RELATIVE);
        }
        return b;
    }

    private boolean isNearNow(String text) {
        if (text.length() < 20 || text.charAt(4) != '-' || text.charAt(10) != 'T') {
            return false;
        }
        try {
            long time = java.time.OffsetDateTime.parse(text).toInstant().toEpochMilli();
            return Math.abs(time - System.currentTimeMillis()) < 36 * 3600 * 1000L;
        } catch (RuntimeException e) {
            return false;
        }
    }

}
