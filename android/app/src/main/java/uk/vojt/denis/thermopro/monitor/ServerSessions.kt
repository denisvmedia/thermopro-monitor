package uk.vojt.denis.thermopro.monitor

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.io.FileNotFoundException
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The proxy's session cookie is encrypted for one saved server address. */
internal class ServerSessions(private val context: Context) {
    fun read(address: String): String? {
        val saved = try {
            file(address).readFully()
        } catch (_: FileNotFoundException) {
            return null
        }
        check(saved.size > NONCE_SIZE) { "The saved session is incomplete." }
        val key = existingKey() ?: return null
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, saved.copyOf(NONCE_SIZE)))
        cipher.updateAAD(address.toByteArray())
        return cipher.doFinal(saved, NONCE_SIZE, saved.size - NONCE_SIZE).toString(Charsets.UTF_8)
    }

    fun save(address: String, cookies: String) {
        val key = existingKey() ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).run {
            init(KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build())
            generateKey()
        }
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        cipher.updateAAD(address.toByteArray())
        check(cipher.iv.size == NONCE_SIZE) { "The session could not be encrypted." }
        val encrypted = cipher.doFinal(cookies.toByteArray())
        val file = file(address)
        val output = file.startWrite()
        try {
            output.write(cipher.iv)
            output.write(encrypted)
            file.finishWrite(output)
        } catch (e: Exception) {
            file.failWrite(output)
            throw e
        }
    }

    fun clear(address: String) {
        val file = file(address)
        file.delete()
        check(!file.baseFile.exists()) { "Could not remove the saved session." }
    }

    private fun file(address: String): AtomicFile {
        val digest = MessageDigest.getInstance("SHA-256").digest(address.toByteArray())
        val name = digest.joinToString("") { "%02x".format(it) }
        return AtomicFile(File(context.noBackupFilesDir, "heatplan-session-$name"))
    }

    private fun existingKey(): SecretKey? = KeyStore.getInstance(STORE).run {
        load(null)
        getKey(ALIAS, null) as? SecretKey
    }

    private companion object {
        const val STORE = "AndroidKeyStore"
        const val ALIAS = "heatplan-server-session"
        const val CIPHER = "AES/GCM/NoPadding"
        const val NONCE_SIZE = 12
    }
}
