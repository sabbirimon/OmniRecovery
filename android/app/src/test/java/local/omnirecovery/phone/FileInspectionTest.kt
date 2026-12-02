package local.omnirecovery.phone

import java.io.ByteArrayInputStream
import org.junit.Assert.*
import org.junit.Test

class FileInspectionTest {
    @Test
    fun hashesCompleteFilesAndExcludesTruncatedHashes() {
        val source = "%PDF-1.7 example".toByteArray()
        val complete = FileInspection.inspect("example.pdf", ByteArrayInputStream(source))
        val duplicate = FileInspection.inspect("renamed.bin", ByteArrayInputStream(source))
        val limited = FileInspection.inspect("example.pdf", ByteArrayInputStream(source), 4)
        assertEquals("PDF", complete.kind)
        assertEquals(complete.sha256, duplicate.sha256)
        assertEquals(source.size.toLong(), complete.bytes)
        assertEquals("size_limit", limited.state)
        assertNull(limited.sha256)
    }

    @Test
    fun overlappingMatchesCrossAReadBoundary() {
        val input = ByteArray(65534) + "aaaaa".toByteArray()
        val report = FileInspection.inspect("test", ByteArrayInputStream(input), keyword = "aaa")
        assertEquals(listOf(65534L,65535L,65536L),report.offsets)
        assertEquals(3L, report.matchCount)
    }

    @Test
    fun encryptedBackupNamesRemainCandidatesAndEmptyFilesAreHashable() {
        val backup = FileInspection.inspect("msgstore.db.crypt15", ByteArrayInputStream(byteArrayOf(1, 2, 3)))
        assertEquals("WhatsApp encrypted backup candidate", backup.kind)
        val empty = FileInspection.inspect("empty", ByteArrayInputStream(byteArrayOf()))
        assertEquals("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", empty.sha256)
    }
}
