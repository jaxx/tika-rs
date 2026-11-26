/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * Golden-output generator for tika-rs. Runs against a tika-app build via the
 * JDK single-file source launcher (see gen.sh); not part of the Rust build.
 *
 *   GoldenGen detect <inputDir> <out.tsv>
 *       one row per file: path, MimeTypes (bytes only), MimeTypes (bytes +
 *       name), DefaultDetector (bytes + name)
 *   GoldenGen rmeta <inputDir> <outDir>
 *       <outDir>/<path>.json: RecursiveParserWrapper metadata list with
 *       XHTML content (same as `tika-app -J -x`), pretty-printed
 */

import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.Stream;

import org.apache.tika.config.loader.TikaLoader;
import org.apache.tika.detect.Detector;
import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.metadata.TikaCoreProperties;
import org.apache.tika.mime.MimeTypes;
import org.apache.tika.parser.ParseContext;
import org.apache.tika.parser.Parser;
import org.apache.tika.parser.RecursiveParserWrapper;
import org.apache.tika.sax.BasicContentHandlerFactory;
import org.apache.tika.sax.RecursiveParserWrapperHandler;
import org.apache.tika.serialization.JsonMetadataList;

public class GoldenGen {

    public static void main(String[] args) throws Exception {
        if (args.length != 3) {
            System.err.println("usage: GoldenGen (detect|rmeta) <inputDir> <out>");
            System.exit(2);
        }
        Path in = Paths.get(args[1]);
        List<Path> files;
        try (Stream<Path> s = Files.walk(in)) {
            files = s.filter(Files::isRegularFile).sorted().collect(Collectors.toList());
        }
        TikaLoader loader = TikaLoader.loadDefault();
        switch (args[0]) {
            case "detect" -> detect(loader, in, files, Paths.get(args[2]));
            case "rmeta" -> rmeta(loader, in, files, Paths.get(args[2]));
            default -> throw new IllegalArgumentException(args[0]);
        }
    }

    static String rel(Path root, Path p) {
        return root.relativize(p).toString().replace('\\', '/');
    }

    static void detect(TikaLoader loader, Path root, List<Path> files, Path out) throws Exception {
        MimeTypes mimeTypes = TikaLoader.getMimeTypes();
        Detector detector = loader.loadDetectors();
        Files.createDirectories(out.toAbsolutePath().getParent());
        try (Writer w = Files.newBufferedWriter(out, StandardCharsets.UTF_8)) {
            w.write("path\tmimetypes\tmimetypes+name\tdefault\n");
            for (Path f : files) {
                String name = f.getFileName().toString();
                w.write(rel(root, f) + "\t" + run(mimeTypes, f, null) + "\t"
                        + run(mimeTypes, f, name) + "\t" + run(detector, f, name) + "\n");
            }
        }
        System.err.println("detect: " + files.size() + " files -> " + out);
    }

    /** Detect from a fresh stream; name == null means bytes only. */
    static String run(Detector d, Path f, String name) {
        Metadata m = new Metadata();
        if (name != null) {
            m.set(TikaCoreProperties.RESOURCE_NAME_KEY, name);
        }
        byte[] bytes;
        try {
            bytes = Files.readAllBytes(f);
        } catch (Exception e) {
            return "ERROR:" + e.getClass().getSimpleName();
        }
        // From bytes, so a Path never leaks the file name into detection.
        try (TikaInputStream tis = TikaInputStream.get(bytes)) {
            return d.detect(tis, m, new ParseContext()).toString();
        } catch (Throwable e) {
            return "ERROR:" + e.getClass().getSimpleName();
        }
    }

    static void rmeta(TikaLoader loader, Path root, List<Path> files, Path outDir) throws Exception {
        Parser parser = loader.loadAutoDetectParser();
        int failed = 0;
        for (Path f : files) {
            Path out = outDir.resolve(rel(root, f) + ".json");
            Files.createDirectories(out.getParent());
            ParseContext context = loader.loadParseContext();
            Metadata metadata = Metadata.newInstance(context);
            RecursiveParserWrapperHandler handler = new RecursiveParserWrapperHandler(
                    new BasicContentHandlerFactory(BasicContentHandlerFactory.HANDLER_TYPE.XML, -1));
            try (TikaInputStream tis = TikaInputStream.get(f, metadata)) {
                new RecursiveParserWrapper(parser).parse(tis, handler, metadata, context);
            } catch (Throwable e) {
                failed++; // container exception is recorded on the first metadata object
            }
            List<Metadata> list = handler.getMetadataList();
            loader.loadMetadataFilters().filter(list);
            try (Writer w = Files.newBufferedWriter(out, StandardCharsets.UTF_8)) {
                JsonMetadataList.toJson(list, w, true);
            }
        }
        System.err.println("rmeta: " + files.size() + " files (" + failed + " threw) -> " + outDir);
    }
}
