import java.nio.file.*;
import java.util.*;
import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.parser.*;
import org.apache.tika.sax.ToTextContentHandler;

public class Rcp {
    public static void main(String[] a) throws Exception {
        Map<String, String> capture = new LinkedHashMap<>();
        Map<String, String> match = new LinkedHashMap<>();
        for (String line : Files.readAllLines(Paths.get("/w/patterns.tsv"))) {
            String[] f = line.split("\t", 3);
            (f[0].equals("capture") ? capture : match).put(f[1], f[2]);
        }
        RegexCaptureParserConfig config = new RegexCaptureParserConfig();
        config.setCaptureMap(capture);
        config.setMatchMap(match);
        config.setWriteContent(true);
        RegexCaptureParser parser = new RegexCaptureParser(config);
        Metadata m = new Metadata();
        ToTextContentHandler h = new ToTextContentHandler();
        try (TikaInputStream tis = TikaInputStream.get(Paths.get("/w/input.txt"))) {
            parser.parse(tis, h, m, new ParseContext());
        }
        StringBuilder sb = new StringBuilder();
        for (String n : m.names()) {
            sb.append(n).append('=').append(String.join("|", m.getValues(n))).append('\n');
        }
        sb.append("content=").append(h.toString()).append('\n');
        Files.writeString(Paths.get("/w/java.txt"), sb.toString());
    }
}
