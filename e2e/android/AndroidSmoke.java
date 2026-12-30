import com.goodboy008.labelize.Labelize;
import com.goodboy008.labelize.LabelizeException;
import com.goodboy008.labelize.FontRegistry;
import com.goodboy008.labelize.TextOptions;
import java.io.ByteArrayInputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import javax.imageio.ImageIO;

/** Host JVM check of the actual Kotlin/JNI boundary; no Android device is needed. */
public class AndroidSmoke {
    private static boolean hasInk(byte[] png) throws java.io.IOException {
        var image = ImageIO.read(new ByteArrayInputStream(png));
        for (int y = 0; y < image.getHeight(); y++) {
            for (int x = 0; x < image.getWidth(); x++) {
                if ((image.getRGB(x, y) & 255) < 128) return true;
            }
        }
        return false;
    }

    private static byte[] render(byte[] job, TextOptions options) {
        return Labelize.INSTANCE.renderOutputWithTextOptions(
                job, 20, 10, 8, false, false, "zpl", "raster", 1, false, options);
    }

    private static void expectInvalid(Runnable action) {
        try {
            action.run();
            throw new AssertionError("invalid text configuration was accepted");
        } catch (LabelizeException e) {
            if (e.getStage() != Labelize.STAGE_PARSE) throw new AssertionError("incorrect error stage");
        }
    }

    public static void main(String[] args) throws java.io.IOException {
        var numbered = "^XA^FO10,25^FN1^FS^FN1^FDONE^FS^FN1^FDTWO^FS^XZ".getBytes(StandardCharsets.US_ASCII);
        var visible = "^XA^FO10,25^FDONE^FS^FDTWO^FS^XZ".getBytes(StandardCharsets.US_ASCII);
        var nativeFields = "^XA^FO10,25^FDTWO^FS^XZ".getBytes(StandardCharsets.US_ASCII);
        var options = new TextOptions();
        var preview = Labelize.INSTANCE.renderOutputWithTextOptions(
                numbered, 20, 10, 8, false, false, "zpl", "raster", 1, false, options, "labelary");
        if (!Arrays.equals(preview, render(visible, options))
                || !Arrays.equals(render(numbered, options), render(nativeFields, options))
                || Arrays.equals(preview, render(numbered, options))) {
            throw new AssertionError("numbered field mode was ignored or persisted");
        }
        try {
            Labelize.INSTANCE.renderOutputWithTextOptions(
                    numbered, 20, 10, 8, false, false, "zpl", "raster", 1, false, options, "auto");
            throw new AssertionError("invalid numbered field mode was accepted");
        } catch (LabelizeException error) {
            if (error.getStage() != Labelize.STAGE_PARSE) throw error;
        }
        byte[] source = ("^XA^FO20,20^A0N,30,20^FDPage One^FS^XZ"
                + "^XA^FO20,20^A0N,30,20^FDPage Two^FS^XZ").getBytes(StandardCharsets.UTF_8);
        byte[] png = Labelize.INSTANCE.renderOutput(source, 40, 30, 8, false, false, "zpl", "vector", 3, false);
        if (ByteBuffer.wrap(png).getInt(16) != 960 || ByteBuffer.wrap(png).getInt(20) != 720) {
            throw new AssertionError("PNG dimensions");
        }
        byte[] pdf = Labelize.INSTANCE.renderVectorPdf(source, "zpl", 40, 30, 8, true);
        if (!new String(pdf, 0, 4, StandardCharsets.US_ASCII).equals("%PDF")) {
            throw new AssertionError("PDF header");
        }
        byte[] chinese = "^XA^CI28^FO10,10^A0N,32,32^FD中文^FS^XZ".getBytes(StandardCharsets.UTF_8);
        byte[] enabled = render(chinese, new TextOptions("unicode", "ja", true));
        byte[] disabled = render(chinese, new TextOptions());
        byte[] original = Labelize.INSTANCE.renderOutput(
                chinese, 20, 10, 8, false, false, "zpl", "raster", 1, false);
        if (!hasInk(enabled) || hasInk(disabled) || !Arrays.equals(original, disabled)) {
            throw new AssertionError("Unicode mode must be opt-in");
        }

        byte[] greek = "^XA^CI28^FO10,10^A0N,32,32^FDΩЖ^FS^XZ".getBytes(StandardCharsets.UTF_8);
        byte[] missing = "^XA^CI28^FO10,10^A0N,32,32^FD𠀀^FS^XZ".getBytes(StandardCharsets.UTF_8);
        byte[] regular = Files.readAllBytes(Path.of("src/assets/fonts/DejaVuSansMono.ttf"));
        byte[] bold = Files.readAllBytes(Path.of("src/assets/fonts/DejaVuSansMonoBold.ttf"));
        // Use two outlines for the same letters to verify family and locale routing.
        byte[] cjk = "^XA^CI28^FO10,10^AJN,32,32^FDΩЖ^FS^XZ".getBytes(StandardCharsets.UTF_8);
        byte[] sans = "^XA^CI28^FO10,10^ANN,32,32^FDΩЖ^FS^XZ".getBytes(StandardCharsets.UTF_8);
        byte[] arabic = "^XA^CI28^FO10,10^ALN,32,32^FDΩЖ^FS^XZ".getBytes(StandardCharsets.UTF_8);
        FontRegistry family = new FontRegistry();
        expectInvalid(() -> family.registerFamilyBytes("unknown", "jp", regular));
        expectInvalid(() -> family.registerFamilyBytes("cjk", "sc", bold, List.of("zh_CN")));
        family.registerFamilyBytes("cjk", "sc", bold, List.of("zh-CN"));
        TextOptions printer = new TextOptions("printer", null, false, family);
        expectInvalid(() -> render(cjk, printer));
        family.registerFamilyBytes("cjk", "jp", regular)
                .registerFamilyBytes("sans", "latin", regular)
                .registerFamilyBytes("arabic", "arabic", bold);
        expectInvalid(() -> family.registerBytes("sc", regular));
        TextOptions auto = new TextOptions("unicode", null, true, family);
        TextOptions simplified = new TextOptions("unicode", "zh-CN", true, family);
        byte[] baseline = render(greek, new TextOptions("unicode", "zh-CN", true));
        byte[] jp = render(cjk, auto);
        byte[] sc = render(cjk, simplified);
        if (Arrays.equals(jp, sc)
                || !Arrays.equals(render(sans, simplified), jp)
                || !Arrays.equals(render(arabic, auto), sc)
                || !Arrays.equals(render(greek, simplified), baseline)) {
            throw new AssertionError("family override ignored or applied to an unrelated field");
        }

        for (byte[] alias : List.of(cjk, sans, arabic)) {
            if (!Arrays.equals(render(alias, printer), render(alias, auto))) {
                throw new AssertionError("explicit alias ignored the untagged family default");
            }
        }
        family.registerBytes("general", bold);
        if (!Arrays.equals(render(greek, printer), render(greek, new TextOptions()))) {
            throw new AssertionError("general fallback leaked into printer mode");
        }
        expectInvalid(() -> render(cjk, new TextOptions("printer", "zh-CN", false, family)));
        expectInvalid(() -> render(cjk, new TextOptions("printer", null, true, family)));
        byte[] raw = "^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ".getBytes(StandardCharsets.UTF_8);
        if (!hasInk(Labelize.INSTANCE.renderZplToPng(raw, 60, 25, 8, true))) {
            throw new AssertionError("font J did not render raw UTF-8 Chinese");
        }

        FontRegistry fonts = new FontRegistry();
        expectInvalid(() -> fonts.registerBytes("invalid", new byte[4]));
        expectInvalid(() -> fonts.registerBytes("invalid", regular, List.of("ja_JP")));
        FontRegistry other = new FontRegistry();
        TextOptions japanese = new TextOptions("unicode", "ja", true, fonts);
        TextOptions greekOptions = new TextOptions("unicode", "el", true, fonts);
        TextOptions second = new TextOptions("unicode", "ja", true, other);
        byte[] builtIn = render(greek, new TextOptions("unicode", "ja", true));
        List<String> tags = new ArrayList<>(List.of("ja", "ko"));
        fonts.registerBytes("first", regular, tags);
        byte[] custom = render(greek, japanese);
        if (!Arrays.equals(builtIn, render(greek, greekOptions)) || !Arrays.equals(builtIn, render(greek, second))) {
            throw new AssertionError("registration leaked to another locale or instance");
        }
        tags.set(0, "el");
        Arrays.fill(regular, (byte) 0);
        fonts.registerBytes("second", bold, List.of("ja", "el"));
        other.registerBytes("first", bold, List.of("ja"));
        expectInvalid(() -> fonts.registerBytes("first", bold));
        byte[] alternate = render(greek, second);
        if (Arrays.equals(custom, alternate) || Arrays.equals(custom, builtIn)
                || !Arrays.equals(custom, render(greek, japanese))
                || !Arrays.equals(custom, render(greek, new TextOptions("unicode", "ja-JP", true, fonts)))
                || !Arrays.equals(alternate, render(greek, greekOptions))
                || !Arrays.equals(builtIn, render(greek, new TextOptions("unicode", "en", true, fonts)))
                || !Arrays.equals(builtIn, render(greek, new TextOptions("unicode", "ja", true)))) {
            throw new AssertionError("font order, locale selection or registry isolation");
        }
        expectInvalid(() -> render(greek, new TextOptions("printer", null, false, fonts)));
        expectInvalid(() -> render(greek, new TextOptions("printer", "ja")));
        expectInvalid(() -> render(greek, new TextOptions("unicode", "ja_JP")));
        expectInvalid(() -> render(missing, new TextOptions("unicode", null, true)));
        try {
            Labelize.INSTANCE.renderOutput(source, 40, 30, 8, false, false, "zpl", "vector", Double.NaN, false);
            throw new AssertionError("invalid scale was accepted");
        } catch (LabelizeException e) {
            if (e.getStage() != Labelize.STAGE_PARSE) throw new AssertionError("incorrect error stage");
        }
        System.out.println("Kotlin/JNI Unicode mode, instance fonts, vector PNG, PDF, multipage request, and invalid-option exception: PASS");
    }
}
