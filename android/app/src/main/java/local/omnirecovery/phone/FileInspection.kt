package local.omnirecovery.phone

import java.io.InputStream
import java.security.MessageDigest
import java.util.Locale

data class InspectedFile(val name: String, val kind: String, val bytes: Long, val sha256: String?, val state: String, val matchCount: Long = 0, val offsets: List<Long> = emptyList())

object FileInspection {
    fun inspect(name: String, source: InputStream, maxBytes: Long = 256L * 1024 * 1024, keyword: String = ""): InspectedFile {
        require(maxBytes >= 0)
        val digest = MessageDigest.getInstance("SHA-256")
        val block = ByteArray(64 * 1024)
        val prefix = ByteArray(32)
        var prefixLength = 0
        val needle = keyword.toByteArray(Charsets.UTF_8)
        require(needle.size <= 1024)
        // Prefix lengths let a match cross read boundaries and preserve overlapping hits.
        val prefixLengths = IntArray(needle.size)
        var matched = 0
        for (index in 1 until needle.size) {
            while (matched > 0 && needle[index] != needle[matched]) matched = prefixLengths[matched - 1]
            if (needle[index] == needle[matched]) matched++
            prefixLengths[index] = matched
        }
        matched = 0
        var hits = 0L
        val offsets = mutableListOf<Long>()
        var length = 0L
        while (true) {
            val count = source.read(block)
            if (count < 0) break
            if (count == 0) continue
            val copied = minOf(count, prefix.size - prefixLength)
            block.copyInto(prefix, prefixLength, 0, copied)
            prefixLength += copied
            length += count
            if (length > maxBytes) return InspectedFile(name, kind(name, prefix.copyOf(prefixLength)), length, null, "size_limit")
            if (needle.isNotEmpty()) {
                for (i in 0 until count) {
                    while (matched > 0 && block[i] != needle[matched]) matched = prefixLengths[matched - 1]
                    if (block[i] == needle[matched]) matched++
                    if (matched == needle.size) {
                        hits++
                        if (offsets.size < 1000) offsets.add(length - count + i + 1 - needle.size)
                        matched = prefixLengths[matched - 1]
                    }
                }
            }
            digest.update(block, 0, count)
        }
        val hash = digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
        return InspectedFile(name, kind(name, prefix.copyOf(prefixLength)), length, hash, "hashed", hits, offsets)
    }

    private fun kind(name: String, prefix: ByteArray): String {
        val hex = prefix.take(16).joinToString("") { "%02x".format(it.toInt() and 255) }
        val ascii = prefix.toString(Charsets.ISO_8859_1)
        return when {
            ascii.startsWith("SQLite format 3\u0000") -> "SQLite database"
            hex.startsWith("89504e470d0a1a0a") -> "PNG"
            hex.startsWith("ffd8ff") -> "JPEG"
            ascii.startsWith("%PDF-") -> "PDF"
            ascii.length >= 12 && ascii.substring(4, 8) == "ftyp" -> "ISO media container"
            ascii.startsWith("RIFF") -> "RIFF media"
            hex.startsWith("504b0304") -> "ZIP container"
            name.lowercase(Locale.ROOT).substringAfterLast('.') in setOf("crypt12", "crypt14", "crypt15") -> "WhatsApp encrypted backup candidate"
            else -> "Other accessible file"
        }
    }
}
