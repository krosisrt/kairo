// Kairo Regex Checker driver for java.util.regex (Java 21 or later). Built as a native program
// by scripts/build-regex-helpers.sh; also runs as a single-file program: java Driver.java
// stdin: pattern NUL flags NUL replacement NUL has-replacement(0/1) NUL text (UTF-8)
// stdout: one JSON object. Offsets are UTF-16 units.
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.regex.PatternSyntaxException;

public class Driver {
    static String js(String s) {
        if (s == null) return "null";
        StringBuilder b = new StringBuilder("\"");
        for (char c : s.toCharArray()) {
            switch (c) {
                case '"': b.append("\\\""); break;
                case '\\': b.append("\\\\"); break;
                case '\n': b.append("\\n"); break;
                case '\r': b.append("\\r"); break;
                case '\t': b.append("\\t"); break;
                default:
                    if (c < 0x20) b.append(String.format("\\u%04x", (int) c));
                    else b.append(c);
            }
        }
        return b.append('"').toString();
    }

    public static void main(String[] args) throws Exception {
        String in = new String(System.in.readAllBytes(), StandardCharsets.UTF_8);
        String[] p = in.split("\0", 5);
        String pat = p[0];
        String fl = p.length > 1 ? p[1] : "";
        String rep = p.length > 2 ? p[2] : "";
        String has = p.length > 3 ? p[3] : "0";
        String text = p.length > 4 ? p[4] : "";
        String ver = "Java " + System.getProperty("java.version");
        int f = 0;
        if (fl.contains("i")) f |= Pattern.CASE_INSENSITIVE;
        if (fl.contains("m")) f |= Pattern.MULTILINE;
        if (fl.contains("s")) f |= Pattern.DOTALL;
        if (fl.contains("x")) f |= Pattern.COMMENTS;
        if (fl.contains("u")) f |= Pattern.UNICODE_CASE | Pattern.UNICODE_CHARACTER_CLASS;
        Pattern re;
        try {
            re = Pattern.compile(pat, f);
        } catch (PatternSyntaxException e) {
            System.out.println("{\"ok\":false,\"kind\":\"rejected\",\"message\":" + js(e.getDescription())
                + ",\"at\":" + (e.getIndex() >= 0 ? String.valueOf(e.getIndex()) : "null")
                + ",\"version\":" + js(ver) + "}");
            return;
        }
        Matcher m = re.matcher(text);
        int groups = m.groupCount();
        String[] names = new String[groups + 1];
        // Pattern.namedGroups() is Java 20 and later (the helper is built with 21+).
        for (Map.Entry<String, Integer> e : re.namedGroups().entrySet()) names[e.getValue()] = e.getKey();
        StringBuilder ms = new StringBuilder("[");
        int total = 0;
        boolean more = false;
        while (m.find()) {
            total++;
            if (total <= 1000) {
                if (total > 1) ms.append(',');
                ms.append('[').append(m.start()).append(',').append(m.end()).append(",[");
                for (int i = 1; i <= groups; i++) {
                    if (i > 1) ms.append(',');
                    if (m.start(i) < 0) ms.append("null");
                    else ms.append('[').append(m.start(i)).append(',').append(m.end(i)).append(']');
                }
                ms.append("]]");
            }
            if (total >= 100000) { more = true; break; }
        }
        ms.append(']');
        String replaced = null, repErr = null;
        if (has.equals("1")) {
            try { replaced = re.matcher(text).replaceAll(rep); } catch (Exception e) { repErr = e.getMessage(); }
        }
        StringBuilder nb = new StringBuilder("[");
        for (int i = 0; i <= groups; i++) { if (i > 0) nb.append(','); nb.append(js(names[i])); }
        nb.append(']');
        System.out.println("{\"ok\":true,\"version\":" + js(ver) + ",\"names\":" + nb + ",\"matches\":" + ms
            + ",\"total\":" + total + ",\"more\":" + more + ",\"replaced\":" + js(replaced)
            + (repErr != null ? ",\"replaceError\":" + js(repErr) : "") + "}");
    }
}
