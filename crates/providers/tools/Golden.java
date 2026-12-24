import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.node.ArrayNode;
import com.fasterxml.jackson.databind.node.ObjectNode;
import com.sun.net.httpserver.HttpServer;
import jakarta.ws.rs.client.Client;
import jakarta.ws.rs.client.ClientRequestContext;
import jakarta.ws.rs.client.ClientRequestFilter;
import jakarta.ws.rs.core.Response;
import org.traccar.MainModule;
import org.traccar.config.Config;
import org.traccar.config.Keys;
import org.traccar.forward.EventData;
import org.traccar.forward.PositionData;
import org.traccar.geolocation.GeolocationProvider;
import org.traccar.helper.ObjectMapperContextResolver;
import org.traccar.mapmatcher.MapMatcher;
import org.traccar.model.Device;
import org.traccar.model.Event;
import org.traccar.model.Geofence;
import org.traccar.model.Maintenance;
import org.traccar.model.Network;
import org.traccar.model.Position;
import org.traccar.speedlimit.SpeedLimitProvider;

import java.io.File;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/**
 * Runs the cases of vectors/providers.json through Traccar's own classes and stores what they did.
 * The HTTP client answers from the case, so nothing leaves the machine.
 *
 * With tracker-server.jar and lib/ of a Traccar 6.18.1 installation in $T:
 * java -cp "$T/tracker-server.jar:$T/lib/*" tools/Golden.java vectors/providers.json
 */
public class Golden {

    static final ObjectMapper MAPPER = MainModule.provideObjectMapper();

    static Config config(JsonNode testCase) throws Exception {
        Config config = new Config();
        var field = Config.class.getDeclaredField("properties");
        field.setAccessible(true);
        var properties = (java.util.Properties) field.get(config);
        testCase.get("config").properties().forEach(e -> properties.put(e.getKey(), e.getValue().asText()));
        return config;
    }

    static class Recorder implements ClientRequestFilter {

        final ObjectNode expected;
        final JsonNode testCase;

        Recorder(ObjectNode expected, JsonNode testCase) {
            this.expected = expected;
            this.testCase = testCase;
        }

        @Override
        public void filter(ClientRequestContext context) throws java.io.IOException {
            ObjectNode request = expected.putObject("request");
            request.put("method", context.getMethod());
            request.put("url", context.getUri().toString());
            ObjectNode headers = request.putObject("headers");
            context.getStringHeaders().forEach((name, values) -> headers.set(name, MAPPER.valueToTree(values)));
            if (context.hasEntity()) {
                Object entity = context.getEntity();
                request.put("body", entity instanceof String text ? text : MAPPER.writeValueAsString(entity));
            }
            int status = testCase.path("status").asInt(200);
            String body = testCase.has("response") ? testCase.get("response").toString() : "";
            context.abortWith(Response.status(status).type("application/json").entity(body).build());
        }
    }

    interface Body {
        void run(Config config, Client client, JsonNode testCase, ObjectNode expected) throws Exception;
    }

    static void each(ObjectNode root, String section, Body body) throws Exception {
        for (JsonNode node : root.get(section)) {
            ObjectNode testCase = (ObjectNode) node;
            testCase.remove("expected");
            ObjectNode expected = MAPPER.createObjectNode();
            Config config = config(testCase);
            Client client = MainModule.provideClientBuilder(config, new ObjectMapperContextResolver(MAPPER)).build();
            client.register(new Recorder(expected, testCase));
            try {
                body.run(config, client, testCase, expected);
            } catch (Throwable e) {
                expected.put("error", String.valueOf(e));
            }
            testCase.set("expected", expected);
        }
    }

    static String await(CompletableFuture<?> future) {
        try {
            future.get(3, TimeUnit.SECONDS);
            return null;
        } catch (java.util.concurrent.ExecutionException e) {
            return String.valueOf(e.getCause());
        } catch (Exception e) {
            return "no answer: " + e;
        }
    }

    static <T> T read(JsonNode testCase, String name, Class<T> type) throws Exception {
        return testCase.has(name) ? MAPPER.treeToValue(testCase.get(name), type) : null;
    }

    public static void main(String[] arguments) throws Exception {
        Locale.setDefault(Locale.US);
        File file = new File(arguments[0]);
        ObjectNode root = (ObjectNode) MAPPER.readTree(file);

        each(root, "geocoders", (config, client, testCase, expected) -> {
            var geocoder = MainModule.provideGeocoder(config, client, null);
            expected.put("address", geocoder.getAddress(
                    testCase.get("latitude").asDouble(), testCase.get("longitude").asDouble(), null));
        });

        each(root, "geolocation", (config, client, testCase, expected) -> {
            var done = new CompletableFuture<Void>();
            MainModule.provideGeolocationProvider(config, client).getLocation(
                    read(testCase, "network", Network.class), new GeolocationProvider.LocationProviderCallback() {
                @Override
                public void onSuccess(double latitude, double longitude, double accuracy) {
                    expected.set("location", MAPPER.valueToTree(List.of(latitude, longitude, accuracy)));
                    done.complete(null);
                }

                @Override
                public void onFailure(Throwable e) {
                    done.completeExceptionally(e);
                }
            });
            expected.put("error", await(done));
        });

        each(root, "speedLimits", (config, client, testCase, expected) -> {
            var done = new CompletableFuture<Void>();
            MainModule.provideSpeedLimitProvider(config, client).getSpeedLimit(
                    testCase.get("latitude").asDouble(), testCase.get("longitude").asDouble(),
                    new SpeedLimitProvider.SpeedLimitProviderCallback() {
                @Override
                public void onSuccess(double speedLimit) {
                    expected.put("speedLimit", speedLimit);
                    done.complete(null);
                }

                @Override
                public void onFailure(Throwable e) {
                    done.completeExceptionally(e);
                }
            });
            expected.put("error", await(done));
        });

        each(root, "mapMatchers", (config, client, testCase, expected) -> {
            var done = new CompletableFuture<Void>();
            MainModule.provideMapMatcher(config, client).getPoint(
                    testCase.get("latitude").asDouble(), testCase.get("longitude").asDouble(),
                    new MapMatcher.MapMatcherCallback() {
                @Override
                public void onSuccess(double latitude, double longitude) {
                    expected.set("point", MAPPER.valueToTree(List.of(latitude, longitude)));
                    done.complete(null);
                }

                @Override
                public void onFailure(Throwable e) {
                    done.completeExceptionally(e);
                }
            });
            expected.put("error", await(done));
        });

        try (var socket = new DatagramSocket(0, InetAddress.getLoopbackAddress())) {
            socket.setSoTimeout(1000);
            each(root, "positionForwarders", (config, client, testCase, expected) -> {
                String url = config.getString(Keys.FORWARD_URL);
                config.setString(Keys.FORWARD_URL,
                        url.replace("PORT", String.valueOf(socket.getLocalPort())));
                PositionData data = new PositionData();
                data.setPosition(read(testCase, "position", Position.class));
                data.setDevice(read(testCase, "device", Device.class));
                expected.put("json", MAPPER.writeValueAsString(data));
                var executor = Executors.newSingleThreadExecutor(Thread.ofPlatform().daemon().factory());
                var forwarder = MainModule.providePositionForwarder(config, client, executor, MAPPER, null);
                expected.put("error", await(forwarder.forward(data)));
                if (url.startsWith("udp")) {
                    DatagramPacket packet = new DatagramPacket(new byte[4096], 4096);
                    socket.receive(packet);
                    expected.put("datagram", new String(
                            packet.getData(), 0, packet.getLength(), StandardCharsets.ISO_8859_1));
                }
            });
        }

        each(root, "eventForwarders", (config, client, testCase, expected) -> {
            EventData data = new EventData();
            data.setEvent(read(testCase, "event", Event.class));
            data.setPosition(read(testCase, "position", Position.class));
            data.setDevice(read(testCase, "device", Device.class));
            data.setGeofence(read(testCase, "geofence", Geofence.class));
            data.setMaintenance(read(testCase, "maintenance", Maintenance.class));
            expected.put("error", await(MainModule.provideEventForwarder(config, client, MAPPER).forward(data)));
        });

        each(root, "sms", (config, client, testCase, expected) -> {
            var sms = MainModule.provideSmsManager(config, client);
            expected.put("error", await(sms.sendMessage(
                    testCase.get("phone").asText(), testCase.get("message").asText(), false)));
        });

        root.set("sns", sns());
        MAPPER.writerWithDefaultPrettyPrinter().writeValue(file, root);
        System.exit(0);
    }

    /** Lets the AWS library sign requests for a local server. */
    static ArrayNode sns() throws Exception {
        ArrayNode results = MAPPER.createArrayNode();
        HttpServer server = HttpServer.create(new InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0);
        server.createContext("/", exchange -> {
            ObjectNode result = results.addObject();
            ObjectNode headers = result.putObject("headers");
            String authorization = exchange.getRequestHeaders().getFirst("Authorization");
            headers.put("authorization", authorization);
            String signed = authorization.replaceAll(".*SignedHeaders=([^,]*),.*", "$1");
            for (String name : signed.split(";")) {
                headers.put(name, String.join(",", exchange.getRequestHeaders().get(name)));
            }
            result.put("body", new String(exchange.getRequestBody().readAllBytes(), StandardCharsets.UTF_8));
            byte[] answer = ("<PublishResponse xmlns=\"http://sns.amazonaws.com/doc/2010-03-31/\"><PublishResult>"
                    + "<MessageId>1</MessageId></PublishResult></PublishResponse>").getBytes(StandardCharsets.UTF_8);
            exchange.sendResponseHeaders(200, answer.length);
            exchange.getResponseBody().write(answer);
            exchange.close();
        });
        server.start();
        System.setProperty("aws.endpointUrlSns", "http://127.0.0.1:" + server.getAddress().getPort());
        Config config = new Config();
        config.setString(Keys.SMS_AWS_REGION, "eu-west-1");
        config.setString(Keys.SMS_AWS_ACCESS, "AKIDEXAMPLE");
        config.setString(Keys.SMS_AWS_SECRET, "example-secret");
        var sms = MainModule.provideSmsManager(config, null);
        sms.sendMessage("+15550100", "Hello", false);
        sms.sendMessage("+15550100", "Ärger & 50% ~*+ /x\n😀", false);
        server.stop(0);
        return results;
    }

}
