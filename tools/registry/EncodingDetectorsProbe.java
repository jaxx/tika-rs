// SPDX-License-Identifier: Apache-2.0
//
// Prints the encoding detectors tika-app finds, in order: those of
// new DefaultEncodingDetector() (the ServiceLoader on tika-app's class path)
// and of TikaLoader.loadDefault().loadEncodingDetectors(). Pinned in
// crates/tika-cli/tests/cli_encoding_detectors.rs.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/registry/EncodingDetectorsProbe.java
import org.apache.tika.config.loader.TikaLoader;
import org.apache.tika.detect.CompositeEncodingDetector;
import org.apache.tika.detect.DefaultEncodingDetector;
import org.apache.tika.detect.EncodingDetector;

public class EncodingDetectorsProbe {
    public static void main(String[] args) throws Exception {
        for (EncodingDetector d : new DefaultEncodingDetector().getDetectors()) {
            System.out.println("default " + d.getClass().getName());
        }
        EncodingDetector e = TikaLoader.loadDefault().loadEncodingDetectors();
        System.out.println("loader " + e.getClass().getName());
        if (e instanceof CompositeEncodingDetector c) {
            for (EncodingDetector d : c.getDetectors()) {
                System.out.println("loader " + d.getClass().getName());
            }
        }
    }
}
