// Records test/templates/expected.json.gz with Traccar's own classes, see README.md of this package.
import com.fasterxml.jackson.databind.*; import com.fasterxml.jackson.databind.node.*;
import org.apache.velocity.VelocityContext; import org.apache.velocity.app.VelocityEngine;
import org.traccar.model.*; import org.traccar.notification.*; import org.traccar.database.LocaleManager;
import org.traccar.session.cache.CacheManager; import org.traccar.api.signature.*; import org.traccar.config.*;
import java.io.*; import java.lang.reflect.*; import java.util.*; import java.util.stream.*; import java.nio.file.*;

public class Render {
  static Server server; static Map<String,BaseModel> objects = new HashMap<>(); static Set<Driver> drivers = new HashSet<>();
  public static class Cache extends CacheManager {
    public Cache() throws Exception { super(null,null,null,null); }
    @Override public Server getServer(){ return server; }
    @Override public <T extends BaseModel> T getObject(Class<T> c, long id){ return (T) objects.get(c.getSimpleName()); }
    @Override public <T extends BaseModel> Set<T> getDeviceObjects(long id, Class<T> c){ return (Set<T>) (Set<?>) drivers; }
  }
  public static class Tokens extends TokenManager {
    public Tokens() throws Exception { super(null,null,null); }
    @Override public String generateToken(long u, Date e, TokenPurpose p){ return "TOKEN"; }
  }
  static <T> T alloc(Class<T> c) throws Exception { Field f = sun.misc.Unsafe.class.getDeclaredField("theUnsafe"); f.setAccessible(true); return (T) ((sun.misc.Unsafe) f.get(null)).allocateInstance(c); }
  static <T> T read(ObjectMapper m, JsonNode n, String k, Class<T> c) throws Exception { return n.hasNonNull(k) ? m.treeToValue(n.get(k), c) : null; }
  public static void main(String[] a) throws Exception {
    TimeZone.setDefault(TimeZone.getTimeZone("UTC")); Locale.setDefault(Locale.ENGLISH);
    ObjectMapper mapper = new ObjectMapper(); mapper.configure(DeserializationFeature.FAIL_ON_UNKNOWN_PROPERTIES, false);
    Config config = new Config(); config.setString(Keys.TEMPLATES_ROOT, a[1] + "/templates"); config.setString(Keys.WEB_LOCALIZATION_PATH, a[1] + "/templates/translations");
    Properties p = new Properties(); p.setProperty("resource.loader.file.path", a[1] + "/templates/"); p.setProperty("web.url", "https://fleet.example");
    VelocityEngine engine = new VelocityEngine(); engine.init(p);
    LocaleManager locales = new LocaleManager(config, mapper);
    TextTemplateFormatter text = new TextTemplateFormatter(engine, alloc(Tokens.class), locales, config);
    NotificationFormatter formatter = new NotificationFormatter(locales, alloc(Cache.class), text);
    JsonNode root = mapper.readTree(new File(a[0])); ArrayNode out = mapper.createArrayNode();
    for (JsonNode c : root.get("cases")) for (JsonNode l : root.get("languages")) for (JsonNode t : root.get("templates")) {
      String name = t.asText();
      server = read(mapper, c, "server", Server.class); User user = read(mapper, c, "user", User.class); user.set("language", l.asText());
      objects.clear(); drivers.clear();
      Device device = read(mapper, c, "device", Device.class); objects.put("Device", device);
      objects.put("Geofence", read(mapper, c, "geofence", Geofence.class)); objects.put("Maintenance", read(mapper, c, "maintenance", Maintenance.class));
      Driver driver = read(mapper, c, "driver", Driver.class); if (driver != null) drivers.add(driver);
      NotificationMessage m; try {
      if (name.matches(".*Expiration.*|scheduledReport")) {
        VelocityContext v = text.prepareContext(server, user, TokenPurpose.NOTIFICATIONS);
        if (name.equals("scheduledReport")) v.put("reportUrl", c.get("reportUrl").asText());
        else { v.put("expiration", mapper.treeToValue(c.get("expiration"), Date.class)); if (name.startsWith("device")) v.put("device", device); }
        m = text.formatMessage(v, name, false);
      } else {
        Event e = read(mapper, c, "event", Event.class); e.setType(name);
        m = formatter.formatMessage(null, user, e, read(mapper, c, "position", Position.class));
      }
      } catch (org.apache.velocity.exception.ParseErrorException x) { System.out.println("BROKEN "+l+" "+name); continue; }
      ArrayNode r = out.addArray(); r.add(c.get("name").asText()); r.add(l.asText()); r.add(name); r.add(m.subject()); r.add(m.digest()); r.add(m.body());
    }
    mapper.writeValue(new File(a[2]), out);
  }
}
