import com.goodboy008.labelize.Labelize
import javax.imageio.ImageIO

/** Exercise Kotlin default arguments through the real host JNI library. */
private fun checkQuality(language: String, preview: ByteArray, monochrome: ByteArray) {
    for ((bytes, antialias) in listOf(preview to true, monochrome to false)) {
        val raster = ImageIO.read(bytes.inputStream()).raster
        val samples = IntArray(raster.width * raster.height)
        raster.getSamples(0, 0, raster.width, raster.height, 0, samples)
        check(samples.any { it == 0 }) { "$language produced no black pixels" }
        check(samples.any { it in 1..254 } == antialias) { "$language antialias=$antialias" }
    }
}

fun main() {
    val zpl = "^XA^FO8,8^A0N,32,30^FDAb8^FS^XZ".toByteArray()
    val epl = "N\nA8,8,0,4,1,1,N,\"Ab8\"\nP1\n".toByteArray()
    val tspl = "SIZE 24 mm,12 mm\nDIRECTION 1\nCLS\nTEXT 8,8,\"4\",0,1,1,\"Ab8\"\nPRINT 1\n".toByteArray()
    val cpcl = "! 0 200 200 96 1\nTEXT 4 0 8 8 Ab8\nPRINT\n".toByteArray()
    val dpl = "\u0002L\rD11\r191100400100005Ab8\rE\r".toByteArray()
    with(Labelize) {
        checkQuality(
            "ZPL",
            renderZplToPng(zpl, 24.0, 12.0),
            renderZplToPng(zpl, 24.0, 12.0, antialias = false),
        )
        checkQuality(
            "EPL",
            renderEplToPng(epl, 24.0, 12.0),
            renderEplToPng(epl, 24.0, 12.0, antialias = false),
        )
        checkQuality(
            "TSPL",
            renderTsplToPng(tspl, 24.0, 12.0),
            renderTsplToPng(tspl, 24.0, 12.0, antialias = false),
        )
        checkQuality(
            "CPCL",
            renderCpclToPng(cpcl, 24.0, 12.0),
            renderCpclToPng(cpcl, 24.0, 12.0, antialias = false),
        )
        checkQuality(
            "DPL",
            renderDplToPng(dpl, 24.0, 12.0),
            renderDplToPng(dpl, 24.0, 12.0, antialias = false),
        )
        checkQuality(
            "Scaled PNG",
            renderScaledPng(zpl, 2.0, "zpl", 24.0, 12.0),
            renderScaledPng(zpl, 2.0, "zpl", 24.0, 12.0, antialias = false),
        )
    }
    println("Kotlin/JNI grayscale preview and black-and-white PNG: PASS")
}
