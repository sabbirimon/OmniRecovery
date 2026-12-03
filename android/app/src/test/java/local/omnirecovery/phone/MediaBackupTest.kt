package local.omnirecovery.phone

import java.io.ByteArrayOutputStream
import org.junit.Assert.*
import org.junit.Test

class MediaBackupTest {
    @Test
    fun pickerMediaNamesArePortableAndUniqueAlongsideLocalFiles() {
        val used = mutableSetOf("holiday.jpg", "selected-media-2.jpg")
        assertEquals("Camera.png", TransferArchive.selectedMediaName("Camera.png", "png", 1, used))
        assertEquals("selected-media-3.jpg", TransferArchive.selectedMediaName("Holiday.JPG", "jpg", 2, used))
        assertEquals("selected-media-4.mp4", TransferArchive.selectedMediaName("../movie.mp4", "mp4", 4, used))
        assertEquals("selected-media-5.bin", TransferArchive.selectedMediaName(null, "../jpg", 5, used))
    }

    @Test
    fun selectedMediaRoundTripsThroughEncryptedArchiveWithDuplicateProviderNames() {
        val pass = "test-only-passphrase".toCharArray()
        val used = mutableSetOf<String>()
        val inputs = listOf("first preview".toByteArray(), "second preview".toByteArray())
        val files = inputs.mapIndexed { index, bytes ->
            val name = TransferArchive.selectedMediaName("IMG.jpg", "jpg", index + 1, used)
            ArchiveInput(name) { bytes.inputStream() }
        }
        val archive = ByteArrayOutputStream()
        val sent = TransferArchive.write(archive, pass, files)
        val restored = linkedMapOf<String, ByteArrayOutputStream>()
        val sink = object : ArchiveSink {
            private lateinit var current: ByteArrayOutputStream
            override fun begin(path: String) {
                current = ByteArrayOutputStream()
                restored[path] = current
            }
            override fun write(data: ByteArray, offset: Int, length: Int) {
                current.write(data, offset, length)
            }
        }
        assertEquals(sent, TransferArchive.read(archive.toByteArray().inputStream(), pass, sink))
        assertEquals(listOf("IMG.jpg", "selected-media-2.jpg"), restored.keys.toList())
        restored.values.forEachIndexed { index, bytes -> assertArrayEquals(inputs[index], bytes.toByteArray()) }
    }
}
