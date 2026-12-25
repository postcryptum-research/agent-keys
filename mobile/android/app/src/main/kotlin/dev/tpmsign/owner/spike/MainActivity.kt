// P0 spike (docs/MOBILE_OWNER_PLAN.md, phase P0; docs/MOBILE_OWNER_DESIGN.md §5.2,
// §5.6): does this phone's secure hardware sign a raw 32-byte digest with a
// P-256 key, behind a biometric check, in a form P256Validator accepts?
//
// What it does, and nothing more:
//   1. says which tier the key will get — StrongBox or TEE only — with the
//      notice from §5.6;
//   2. creates the key with the design's exact parameters and exports the
//      slot's attestation chain (DER files) for the laptop to verify;
//   3. signs the golden userOpHash from owner-core's tests with
//      NONEwithECDSA inside a BiometricPrompt, converts DER to r‖s, normalizes
//      low-s, and writes a vector JSON the repository's tests understand.
// Files land in the app's external files directory: `adb pull` them.
//
// P1 (design §2.1, §3, §4): button 4 enrolls this phone for an account from
// the laptop's enrollment QR — a NEW key per account (§5.1), attested with a
// challenge bound to the request (§5.2), the §5.6 notice acknowledged first;
// button 3 signs a root operation for an enrolled account behind the
// fingerprint prompt.
//
// P2: owner-core runs on the phone (uniffi, `build-core.sh`). Button 3 shows
// the decoded operation from one parse and signs the userOpHash the core
// recomputed — never the laptop's number (design §6, §7). The core names
// the project's contracts from its embedded table (§6.7); Sign is enabled
// once the review has been scrolled to its end (§6.6). Button 4 opens the
// enrollment through the core too, which splits the laptop's pins (§4.3).
//
// Issue #38: either scan button also answers the laptop's question whether
// this phone holds a key (§2.2, §2.4), which a handover waits for; and a key
// whose enrollment the laptop did not confirm is kept, not deleted.
package dev.tpmsign.owner.spike

import android.content.Context
import android.graphics.Typeface
import android.os.Build
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.StyleSpan
import android.view.ViewTreeObserver
import android.os.Bundle
import android.os.SystemClock
import androidx.appcompat.app.AlertDialog
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import android.util.Log
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import org.json.JSONArray
import org.json.JSONObject
import uniffi.owner_core.*
import java.net.HttpURLConnection
import java.net.URL
import java.util.Base64
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import java.io.File
import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec

class MainActivity : AppCompatActivity() {
    companion object {
        const val TAG = "tpmsign-p0"
        const val ALIAS = "tpmsign-p0-owner"
        /** One key per enrolled account (§5.1): alias by chain and account. */
        fun aliasFor(chainId: String, account: String) = "tpmsign-owner-$chainId-${account.lowercase()}"
        const val APP_VERSION = "0.4.26"
        /** Added to a failed request to the laptop's session, a plain HTTP request on the local network. */
        const val UNREACHABLE = "\n\nThe phone could not reach the laptop's session. Both must be on the same local network; a VPN on the phone can stand in the way."
        const val PREFS = "enrollments"
        /** owner-core `user_op::tests`: the golden operation's userOpHash on chain 31337 (anvil). */
        const val GOLDEN_DIGEST_HEX = "48e286b71f896beef7a0b4d23fd82d6afae60a64e7976118de492a2fba4c1947"
        const val GOLDEN_MESSAGE = "TPM_sign: P0 golden userOpHash (owner-core user_op test, chain 31337)"
        val P256_N = BigInteger("FFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551", 16)
        val P256_HALF_N: BigInteger = P256_N.shiftRight(1)
        const val MAX_REQUEST_BYTES = 64 * 1024
        /**
         * A fetch of the request: how long one try may take to connect (the laptop on the local network answers
         * in milliseconds), how long tries go on after the first, and the pause between them. Short tries made
         * often, so that each takes the network the phone has by then: with its Wi-Fi off, a phone tries over
         * mobile data, and one try of ten seconds there outlasted the Wi-Fi coming back (2026-11-29).
         */
        const val GET_CONNECT_MS = 3_000
        const val GET_RETRY_WINDOW_MS = 30_000L
        const val GET_RETRY_PAUSE_MS = 1_000L
    }

    private lateinit var out: TextView
    private val keyStore: KeyStore by lazy { KeyStore.getInstance("AndroidKeyStore").apply { load(null) } }
    /** The tier the key creation path gave us (§5.6: on API 30 this is how we know). */
    private var tier: String = "none"

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pad = (16 * resources.displayMetrics.density).toInt()
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(pad, pad, pad, pad) }
        out = TextView(this).apply { setTextIsSelectable(true); textSize = 13f }
        val create = Button(this).apply { text = "1. Create the owner key"; setOnClickListener { safely { createKey() } } }
        val sign = Button(this).apply { text = "2. Sign the golden digest (fingerprint)"; setOnClickListener { safely { signGolden() } } }
        val wipe = Button(this).apply { text = "Delete the P0 key"; setOnClickListener { safely { deleteKey() } } }
        val delete = Button(this).apply { text = "Delete an enrollment…"; setOnClickListener { safely { chooseEnrollmentToDelete() } } }
        val scan = Button(this).apply { text = "3. Scan the laptop's QR and sign (P1)"; setOnClickListener { safely { startScan() } } }
        val enroll = Button(this).apply { text = "4. Enroll this phone for an account (P1)"; setOnClickListener { safely { startScan(enrollOnly = true) } } }
        column.addView(create); column.addView(sign); column.addView(scan); column.addView(enroll); column.addView(delete); column.addView(wipe)
        // The development build's own action, as on the iPhone: one tap, no question and no
        // fingerprint. A regular build does not have it, and deletes any key, a test chain's
        // too, by "Delete an enrollment…" alone (AK8-14)
        if (developmentBuild()) {
            column.addView(Button(this).apply { text = "Delete test-chain enrollments (anvil 31337)"; setOnClickListener { safely { deleteTestEnrollments() } } })
        }
        column.addView(out)
        setContentView(ScrollView(this).apply { addView(column) })

        savedInstanceState?.getCharSequence("out")?.let { out.text = it }
        say("Android API ${Build.VERSION.SDK_INT}; owner-core ${coreVersion()} loaded")
        say("StrongBox feature: ${packageManager.hasSystemFeature("android.hardware.strongbox_keystore")}")
        val bm = BiometricManager.from(this).canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG)
        say("BIOMETRIC_STRONG available: ${bm == BiometricManager.BIOMETRIC_SUCCESS} (code $bm)")
        if (keyStore.containsAlias(ALIAS)) { say("key $ALIAS exists"); describeKey() } else say("no key yet")
        listEnrollments()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putCharSequence("out", out.text)
    }

    // ---- 1. key creation (design §5.2) -------------------------------------

    private fun createKey() {
        if (keyStore.containsAlias(ALIAS)) { say("key exists; delete it first"); return }
        generateKey(ALIAS, MessageDigest.getInstance("SHA-256").digest("TPM_sign/P0/enroll".toByteArray()))
        say("key created; tier by creation path: $tier")
        describeKey(ALIAS)
        exportAttestation(ALIAS)
    }

    /** §5.2's parameters; StrongBox first, the TEE on StrongBoxUnavailableException. Sets [tier]. */
    private fun generateKey(alias: String, challenge: ByteArray) {
        fun spec(strongBox: Boolean) = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
            .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
            // NONE for P256Validator today, SHA256 for plan B (§11.1): both set at creation
            .setDigests(KeyProperties.DIGEST_NONE, KeyProperties.DIGEST_SHA256)
            .setUserAuthenticationRequired(true)
            // a biometric check on every use (D2: biometric only by default)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            .setInvalidatedByBiometricEnrollment(true)
            .setUnlockedDeviceRequired(true)
            .setAttestationChallenge(challenge)
            .apply { if (strongBox) setIsStrongBoxBacked(true) }
            .build()
        val kpg = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
        tier = try {
            kpg.initialize(spec(true)); kpg.generateKeyPair(); "strongbox"
        } catch (e: StrongBoxUnavailableException) {
            say("StrongBox unavailable (${e.message}); retrying in the TEE")
            kpg.initialize(spec(false)); kpg.generateKeyPair(); "tee"
        }
        // API 31+ confirms the tier from the key itself (§5.6)
        val priv = keyStore.getKey(alias, null) as PrivateKey
        val info = KeyFactory.getInstance(priv.algorithm, "AndroidKeyStore").getKeySpec(priv, KeyInfo::class.java)
        require(info.isInsideSecureHardware) { "the key is not in secure hardware; refusing to use it" }
        if (Build.VERSION.SDK_INT >= 31) {
            tier = when (info.securityLevel) {
                KeyProperties.SECURITY_LEVEL_STRONGBOX -> "strongbox"
                KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "tee"
                else -> "unknown(${info.securityLevel})"
            }
        }
    }

    private fun describeKey(alias: String = ALIAS) {
        val priv = keyStore.getKey(alias, null) as PrivateKey
        val info = KeyFactory.getInstance(priv.algorithm, "AndroidKeyStore").getKeySpec(priv, KeyInfo::class.java)
        say("isInsideSecureHardware: ${info.isInsideSecureHardware}")
        if (Build.VERSION.SDK_INT >= 31) {
            val lvl = when (info.securityLevel) {
                KeyProperties.SECURITY_LEVEL_STRONGBOX -> "STRONGBOX"
                KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "TRUSTED_ENVIRONMENT"
                KeyProperties.SECURITY_LEVEL_SOFTWARE -> "SOFTWARE"
                KeyProperties.SECURITY_LEVEL_UNKNOWN_SECURE -> "UNKNOWN_SECURE"
                else -> "UNKNOWN(${info.securityLevel})"
            }
            say("KeyInfo.securityLevel (API 31+): $lvl")
            tier = when (lvl) { "STRONGBOX" -> "strongbox"; "TRUSTED_ENVIRONMENT" -> "tee"; else -> lvl.lowercase() }
        }
        say("user auth required: ${info.isUserAuthenticationRequired}, validity ${info.userAuthenticationValidityDurationSeconds}s, auth type ${info.userAuthenticationType}")
        val (x, y) = publicXY(alias)
        say("public key\n  x = 0x$x\n  y = 0x$y")
        say(notice())
    }

    /** The §5.6 notice. */
    private fun notice(): String = when (tier) {
        "strongbox" -> "This phone keeps the owner key in a separate secure chip (StrongBox)."
        "tee" -> "NOTICE — this phone keeps keys in its processor's trusted mode (TEE), not in a separate " +
            "secure chip. The key cannot be copied and signs only after your fingerprint, but a bug in the " +
            "trusted OS or a physical attack on the chip could reach it. A phone with StrongBox, or an iPhone, " +
            "protects the owner key better. (docs/MOBILE_OWNER_DESIGN.md §5.6)"
        else -> "WARNING — key tier $tier: not hardware-backed. Do not use this phone as an owner key."
    }

    private fun publicXY(alias: String = ALIAS): Pair<String, String> {
        val pub = keyStore.getCertificate(alias).publicKey as ECPublicKey
        return Pair(pub.w.affineX.hex32(), pub.w.affineY.hex32())
    }

    private fun exportAttestation(alias: String) {
        val chain = keyStore.getCertificateChain(alias)
        val dir = filesDir()
        chain.forEachIndexed { i, c -> File(dir, "attest-$i.der").writeBytes(c.encoded) }
        say("attestation chain: ${chain.size} certificates → ${dir.path}/attest-*.der")
    }

    // ---- 2. signing (design §5.2: NONEwithECDSA inside a BiometricPrompt) --

    private fun signGolden() {
        if (!keyStore.containsAlias(ALIAS)) { say("create the key first"); return }
        val digest = GOLDEN_DIGEST_HEX.hexToBytes()
        val priv = keyStore.getKey(ALIAS, null) as PrivateKey
        val sig = Signature.getInstance("NONEwithECDSA").apply { initSign(priv) }
        val prompt = BiometricPrompt(this, ContextCompat.getMainExecutor(this), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                safely {
                    val s = result.cryptoObject!!.signature!!
                    s.update(digest)
                    val der = s.sign()
                    val (r, sv) = derToRs(der)
                    val sLow = if (sv > P256_HALF_N) P256_N.subtract(sv) else sv
                    val (x, y) = publicXY()
                    val json = """
                        |{
                        |  "backend": "android-keystore",
                        |  "tier": "$tier",
                        |  "message": "$GOLDEN_MESSAGE",
                        |  "digest": "0x$GOLDEN_DIGEST_HEX",
                        |  "r": "0x${r.hex32()}",
                        |  "s": "0x${sLow.hex32()}",
                        |  "x": "0x$x",
                        |  "y": "0x$y"
                        |}
                        |""".trimMargin()
                    File(filesDir(), "p0-vector.json").writeText(json)
                    say("signed after biometric; DER ${der.size} bytes; low-s applied: ${sLow != sv}")
                    say(json)
                    say("→ ${filesDir().path}/p0-vector.json")
                    Log.i(TAG, json)
                }
            }
            override fun onAuthenticationError(code: Int, msg: CharSequence) { say("biometric error $code: $msg") }
            override fun onAuthenticationFailed() { say("biometric not recognised, try again") }
        })
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle("Sign a root operation")
            .setSubtitle("userOpHash 0x${GOLDEN_DIGEST_HEX.take(8)}…${GOLDEN_DIGEST_HEX.takeLast(6)}")
            .setNegativeButtonText("Cancel")
            .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
            .build()
        prompt.authenticate(info, BiometricPrompt.CryptoObject(sig))
    }

    // ---- 3. P1: the LAN session (design §3, §4) — blind signing of the
    // laptop's userOpHash after the commitment check. Decoding and display of
    // the operation (P2) come with owner-core on the phone.

    private var enrollOnly = false
    /** The current session's secret, from its QR (§3.2). */
    private var sessionSecret = ""
    private val scanLauncher = registerForActivityResult(ScanContract()) { result ->
        val text = result.contents
        if (text == null) say("scan cancelled") else safely { handleQr(text) }
    }

    private fun startScan(enrollOnly: Boolean = false) {
        this.enrollOnly = enrollOnly
        scanLauncher.launch(ScanOptions().apply {
            setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            setPrompt(if (enrollOnly) "Scan the enrollment QR shown by agent-signer key create --phone" else "Scan the QR shown by agent-signer")
            setBeepEnabled(false)
            setOrientationLocked(false)
        })
    }

    /** `tpmsign:1?u=<url>&h=<commitment>`: owner-core's parser, one implementation of the §3.2 host rule. */
    private fun handleQr(uri: String) {
        val qr = parseQr(uri)
        val url = qr.url
        val commitment = qr.commitment
        // the secret came through the camera and goes nowhere: it only keys the MAC on this session's answers
        sessionSecret = qr.secret
        say("session: $url")
        Thread {
            try {
                val bytes = httpGet(url)
                val got = b64url(sha256(bytes))
                require(got == commitment) { "the served request does not match the QR's commitment; refusing" }
                val kind = JSONObject(String(bytes)).getString("tpmSign")
                runOnUiThread {
                    safely {
                        when (kind) {
                            "enroll-request" -> reviewAndEnroll(bytes, commitment, url)
                            "sign-request" -> { require(!enrollOnly) { "this is a sign request, not an enrollment; use button 3" }; reviewAndSign(bytes, commitment, url) }
                            "health-request" -> showKey(bytes, commitment, url)
                            else -> error("unknown request type $kind")
                        }
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { fail(e, session = true) }
            }
        }.start()
    }

    /** P2: owner-core parses the request once; the screen, the verdict and the digest come from that parse (§6.1). */
    private fun reviewAndSign(bytes: ByteArray, commitment: String, url: String) {
        val now = System.currentTimeMillis() / 1000
        val confirmed = prefs().all.values.map { it.toString() }.filter { isConfirmed(it) }.map { JSONObject(it) }
        val enrolled = confirmed.map { e ->
            FfiEnrolledAccount(
                chainId = e.getString("chainId").toULong(), entryPoint = e.getString("entryPoint"), account = e.getString("account"),
                validator = null, gasCapWei = defaultGasCapWeiFor(e.getString("chainId").toULong()), expertMode = false, pins = pinsOf(e)
            )
        }
        val review = openRequest(bytes, commitment, now.toULong(), enrolled, confirmed.flatMap { mandatesOf(it) })
        val text = review.text()
        val app = FfiApp(platform = "android", version = APP_VERSION)
        val verdict = review.verdict()
        if (verdict is FfiVerdict.Refuse) {
            say("REFUSED by owner-core: ${verdict.reason}\n\n$text")
            val refusal = review.refuse("core", verdict.reason, app)
            Thread { try { httpPost(url, refusal) } catch (_: Exception) {} }.start()
            return
        }
        val warnings = (verdict as? FfiVerdict.SignWithWarnings)?.warnings ?: emptyList()
        say("REVIEW (owner-core ${coreVersion()})\n$text" + if (warnings.isEmpty()) "" else "\nWARNINGS: ${warnings.joinToString("; ")}")
        val alias = aliasFor(review.chainId().toString(), review.account())
        require(keyStore.containsAlias(alias)) { "no key for this account on this phone: enroll it first (button 4)" }
        val refuse = { reason: String ->
            say("refused on the phone ($reason) — telling the laptop")
            val r = review.refuse(reason, null, app)
            Thread { try { httpPost(url, r) } catch (_: Exception) {} }.start()
        }
        // §6.6: one Sign action, enabled once the whole review has been scrolled through; bold
        // effects get a second confirmation in plain words
        val pad = (20 * resources.displayMetrics.density).toInt()
        val body = TextView(this).apply { this.text = render(review, warnings); textSize = 14f; setTextIsSelectable(true); setPadding(pad, pad / 2, pad, pad / 2) }
        val scroll = ScrollView(this).apply { addView(body) }
        val dialog = AlertDialog.Builder(this)
            .setTitle("Sign this operation?")
            .setView(scroll)
            .setNegativeButton("Refuse") { _, _ -> refuse("user") }
            .setPositiveButton("Sign") { _, _ ->
                if (review.needsSecondConfirmation()) {
                    AlertDialog.Builder(this)
                        .setTitle("Are you sure?")
                        .setMessage("This operation:\n\n" + review.effects().joinToString("\n\n"))
                        .setNegativeButton("Refuse") { _, _ -> refuse("user") }
                        .setPositiveButton("Yes, sign") { _, _ -> signReviewed(review, alias, url, app) }
                        .setCancelable(false).show()
                } else signReviewed(review, alias, url, app)
            }
            .setCancelable(false)
            .create()
        dialog.setOnShowListener {
            val sign = dialog.getButton(AlertDialog.BUTTON_POSITIVE)
            sign.isEnabled = false
            val atEnd = { if (!scroll.canScrollVertically(1)) sign.isEnabled = true }
            scroll.viewTreeObserver.addOnScrollChangedListener { atEnd() }
            // a review that fits on the screen needs no scrolling: decide once it is laid out
            scroll.viewTreeObserver.addOnGlobalLayoutListener(object : ViewTreeObserver.OnGlobalLayoutListener {
                override fun onGlobalLayout() { scroll.viewTreeObserver.removeOnGlobalLayoutListener(this); atEnd() }
            })
        }
        dialog.show()
    }

    /** The core's sections (§7.2), rendered generically: titles and effects in bold. */
    private fun render(review: ReviewHandle, warnings: List<String>): CharSequence {
        val out = SpannableStringBuilder()
        fun bold(s: String) {
            val start = out.length
            out.append(s)
            out.setSpan(StyleSpan(Typeface.BOLD), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        for (section in review.sections()) {
            bold(section.title.uppercase() + "\n")
            for (row in section.rows) {
                if (row.emphasis) bold("⚠ ${row.label}: ${row.value}\n") else out.append("${row.label}: ${row.value}\n")
            }
            out.append("\n")
        }
        if (warnings.isNotEmpty()) bold("WARNINGS: ${warnings.joinToString("; ")}\n")
        return out
    }

    private fun pinsOf(record: JSONObject): List<FfiPin> {
        val pins = record.optJSONArray("pins") ?: return emptyList()
        return (0 until pins.length()).map { pins.getJSONObject(it).let { p -> FfiPin(p.getString("address"), p.getString("label")) } }
    }

    /**
     * The mandates this phone signed for an enrollment, in signing order: what a rotation is
     * compared with (#514, item 2). In the enrollment's own record, so they are deleted with it.
     */
    private fun mandatesOf(record: JSONObject): List<FfiMandateRecord> {
        val kept = record.optJSONArray("mandates") ?: return emptyList()
        return (0 until kept.length()).map { kept.getJSONObject(it) }.map { m ->
            FfiMandateRecord(
                chainId = record.getString("chainId").toULong(), account = record.getString("account"), policy = m.getString("policy"),
                permissionId = m.getString("permissionId"), epoch = if (m.has("epoch")) m.getLong("epoch").toUInt() else null,
                permissionData = Base64.getDecoder().decode(m.getString("data"))
            )
        }
    }

    /** Kept before the signature leaves the phone: an answer whose reply is lost may be on chain all the same. */
    private fun keepMandate(review: ReviewHandle, alias: String) {
        val m = review.mandateRecord() ?: return
        val record = JSONObject(prefs().getString(alias, null)!!)
        val kept = (record.optJSONArray("mandates") ?: org.json.JSONArray()).put(
            JSONObject().put("policy", m.policy).put("permissionId", m.permissionId).put("epoch", m.epoch?.toLong())
                .put("data", Base64.getEncoder().encodeToString(m.permissionData))
        )
        if (prefs().edit().putString(alias, record.put("mandates", kept).toString()).commit()) say("kept the mandate ${m.permissionId}, to compare a later rotation with")
        else say("the mandate ${m.permissionId} could not be kept: a later rotation is reviewed without the comparison")
    }

    private fun signReviewed(review: ReviewHandle, alias: String, url: String, app: FfiApp) {
        val digest = review.digestToSign()
        val priv = keyStore.getKey(alias, null) as PrivateKey
        val sig = Signature.getInstance("NONEwithECDSA").apply { initSign(priv) }
        val prompt = BiometricPrompt(this, ContextCompat.getMainExecutor(this), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                safely {
                    val s = result.cryptoObject!!.signature!!
                    s.update(digest)
                    val (x, y) = publicXY(alias)
                    // owner-core converts DER to r‖s, normalizes low-s and verifies before it builds the response
                    val resp = review.finish(s.sign(), (x + y).hexToBytes(), app)
                    keepMandate(review, alias)
                    Thread {
                        try {
                            val reply = httpPost(url, resp)
                            runOnUiThread { say("signed and posted: ${reply.describe()}") }
                        } catch (e: Exception) { runOnUiThread { problem("POST failed: ${e.message}", UNREACHABLE) } }
                    }.start()
                }
            }
            override fun onAuthenticationError(code: Int, msg: CharSequence) {
                say("biometric error $code: $msg — telling the laptop")
                val refusal = review.refuse("user", msg.toString(), app)
                Thread { try { httpPost(url, refusal) } catch (_: Exception) {} }.start()
            }
            override fun onAuthenticationFailed() { say("biometric not recognised, try again") }
        })
        val hashHex = digest.joinToString("") { "%02x".format(it) }
        prompt.authenticate(
            BiometricPrompt.PromptInfo.Builder().setTitle("Sign a root operation")
                .setSubtitle("userOpHash 0x${hashHex.take(8)}…${hashHex.takeLast(6)}")
                .setNegativeButtonText("Refuse")
                .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG).build(),
            BiometricPrompt.CryptoObject(sig)
        )
    }

    // ---- 4. P1: enrollment (design §2.1, §4.3, §5.2, §5.6) --------------------

    private fun reviewAndEnroll(bytes: ByteArray, commitment: String, url: String) {
        val now = System.currentTimeMillis() / 1000
        // owner-core checks the request (commitment, type, version, expiry, the label and the pins as
        // plain text) and splits the laptop's pins by what this build knows itself (§4.3)
        val e = openEnrollment(bytes, commitment, now.toULong())
        val chainId = e.chainId.toString(); val account = e.account; val label = e.label
        val pinsNotice = buildString {
            if (!e.chainKnown) append("This app has no built-in facts for chain $chainId: reviews there name no contract and refuse what they cannot classify.\n\n")
            if (e.pins.isNotEmpty()) append("Names from the laptop — unverified, and shown as such in every review:\n" + e.pins.joinToString("\n") { "${it.address} \"${it.label}\"" } + "\n\n")
            if (e.ignoredPins.isNotEmpty()) append("Names from the laptop that are IGNORED, because this app knows these addresses itself:\n" + e.ignoredPins.joinToString("\n") + "\n\n")
        }
        val alias = aliasFor(chainId, account)
        val unconfirmed = keyStore.containsAlias(alias) && !isConfirmed(prefs().getString(alias, null))
        require(unconfirmed || !keyStore.containsAlias(alias)) { "this phone already holds a key for $account on chain $chainId; a new key needs a handover from the current one (§5.4)" }
        // the tier this phone can give, before the user confirms (§5.6): a dry look, no key yet
        val strongBox = packageManager.hasSystemFeature("android.hardware.strongbox_keystore")
        val tierNotice = if (strongBox) "This phone has StrongBox: the key will live in a separate secure chip."
            else "NOTICE — this phone has no StrongBox. The key will live in the processor's trusted mode (TEE): " +
                "it cannot be copied and signs only after your fingerprint, but a bug in the trusted OS or a physical " +
                "attack on the chip could reach it. A phone with StrongBox, or an iPhone, protects an owner key better."
        say("ENROLLMENT\n  chain $chainId\n  account $account\n  label $label\n  entryPoint ${e.entryPoint}\n  $tierNotice\n$pinsNotice")
        AlertDialog.Builder(this)
            .setTitle("Enroll this phone as the owner key?")
            .setMessage("Account $account on chain $chainId, label \"$label\".\n\n$tierNotice\n\n$pinsNotice" +
                (if (unconfirmed) "An earlier enrollment of this account was never confirmed by the laptop, and this phone never showed its key to the laptop; that key is replaced. If root was handed to it all the same, refuse here.\n\n" else "") +
                "A new key is created on this phone for this account. Nothing changes on-chain until the laptop hands root to it.")
            .setNegativeButton("Refuse") { _, _ ->
                say("enrollment refused — telling the laptop")
                val refusal = JSONObject().put("tpmSign", "enroll-response").put("version", 1).put("request", commitment)
                    .put("result", "refused").put("reason", "user").put("detail", "declined on the phone").put("app", appInfo())
                Thread { try { httpPost(url, refusal.toString().toByteArray()) } catch (_: Exception) {} }.start()
            }
            .setPositiveButton(if (strongBox) "Enroll" else "I understand, enroll") { _, _ ->
                safely {
                    // only after the owner's yes: an unconfirmed key (no 200 from the laptop) was never anyone's root
                    if (unconfirmed) { keyStore.deleteEntry(alias); prefs().edit().remove(alias).apply(); say("discarded the unconfirmed enrollment for $account") }
                    // the attestation challenge binds the key to this exact request (§5.2)
                    val challenge = e.attestationChallenge
                    val record = JSONObject().put("label", label).put("chainId", chainId).put("account", account)
                        .put("entryPoint", e.entryPoint).put("enrolledAt", now).put("state", "pending")
                        .put("pins", JSONArray().also { a -> e.pins.forEach { a.put(JSONObject().put("address", it.address).put("label", it.label)) } })
                    prefs().edit().putString(alias, record.toString()).apply()
                    // only for a key that never left this phone: nothing was posted, so the laptop cannot have it
                    fun discard(why: String) {
                        if (keyStore.containsAlias(alias)) keyStore.deleteEntry(alias)
                        prefs().edit().remove(alias).apply()
                        say("no key was made ($why): scan a new QR to try again")
                    }
                    try {
                        generateKey(alias, challenge)
                        require(tier == "strongbox" || tier == "tee") { "key tier $tier is not one the laptop accepts" }
                    } catch (e: Exception) { discard(e.message ?: e::class.java.simpleName); return@safely }
                    val (x, y) = publicXY(alias)
                    val chain = keyStore.getCertificateChain(alias)
                    val attestation = org.json.JSONArray().also { arr -> chain.forEach { arr.put(Base64.getEncoder().encodeToString(it.encoded)) } }
                    val resp = JSONObject()
                        .put("tpmSign", "enroll-response").put("version", 1).put("request", commitment)
                        .put("result", "enrolled")
                        .put("publicKey", JSONObject().put("x", "0x$x").put("y", "0x$y"))
                        .put("securityLevel", tier).put("deviceCredential", false)
                        .put("attestation", attestation).put("app", appInfo())
                    val fp = fingerprint(x, y)
                    // the fingerprint is the owner's one check on the laptop's side (P1): it must not get lost
                    prefs().edit().putString(alias, record.put("x", "0x$x").put("y", "0x$y").put("tier", tier).toString()).apply()
                    say("new key: tier $tier, ${chain.size} attestation certificates\n  x = 0x$x\n  y = 0x$y\n\n  FINGERPRINT  $fp\n  the laptop asks for at least its first two groups, and confirms the enrollment only then (waiting up to 5 minutes)")
                    showFingerprint(fp, account)
                    Thread {
                        // the laptop answers only after the owner confirmed the fingerprint there (P1): wait for that
                        val reply = try { httpPost(url, resp.toString().toByteArray(), readTimeoutMs = 300_000) } catch (e: Exception) { null }
                        val outcome = reply?.describe() ?: "the POST failed"
                        runOnUiThread {
                            safely {
                                // the key is kept only when the laptop itself says it has the answer
                                if (reply?.confirmed == true) {
                                    // confirmed: the record (§5.4) becomes permanent
                                    prefs().edit().putString(alias, record.put("state", "confirmed").put("tier", tier).put("x", "0x$x").put("y", "0x$y").toString()).apply()
                                    say("enrollment confirmed by the laptop. Next there: owner set-root … --expect-fingerprint $fp --to-phone $label")
                                } else {
                                    // Anything else says nothing about what the laptop has: a lost reply, a reply
                                    // replaced on the way and a real rejection look the same from here. The key is
                                    // kept, unconfirmed: deleting it is the one step that cannot be undone, and the
                                    // laptop may be about to make it root (issue #38).
                                    say("enrollment NOT confirmed ($outcome). The key is kept, unconfirmed: the laptop may have accepted it all the same. If the laptop says \"enrolled\", its handover asks this phone to show the key (--to-phone), which settles it. If it does not, enroll again: the unconfirmed key is replaced then.")
                                    // said where it cannot be missed: the log is under the fingerprint dialog, and the
                                    // owner is looking at the laptop, which may be saying "enrolled"
                                    AlertDialog.Builder(this)
                                        .setTitle("The laptop did not confirm this enrollment")
                                        .setMessage("This phone got no confirmation from the laptop ($outcome).\n\n" +
                                            "The key is kept, unconfirmed. If the laptop says \"enrolled\", it has the key all the same: its handover " +
                                            "will ask this phone to show the key, and that settles it. If the laptop reports a failure, enroll again: " +
                                            "the unconfirmed key is replaced then.")
                                        .setPositiveButton("OK", null)
                                        .setCancelable(false)
                                        .show()
                                }
                            }
                        }
                    }.start()
                }
            }
            .setCancelable(false)
            .show()
    }

    // ---- 5. showing a key (design §2.2, §2.4) ----------------------------------

    /**
     * The laptop asks whether this phone holds a key. owner-core checks the request and decides
     * whether this phone can answer: it can for the key it holds for that account, confirmed by
     * the laptop or not. What the key signs is a check value both sides contribute to.
     */
    private fun showKey(bytes: ByteArray, commitment: String, url: String) {
        val now = System.currentTimeMillis() / 1000
        val held = prefs().all.mapNotNull { (alias, v) ->
            val e = JSONObject(v.toString())
            if (!e.has("x") || !keyStore.containsAlias(alias)) null
            else FfiHeldKey(
                chainId = e.getString("chainId").toULong(), account = e.getString("account"),
                publicKey = (e.getString("x").removePrefix("0x") + e.getString("y").removePrefix("0x")).hexToBytes()
            )
        }
        val health = openHealth(bytes, commitment, now.toULong(), held)
        val app = FfiApp(platform = "android", version = APP_VERSION)
        val fp = health.fingerprint()
        health.cannot()?.let { why ->
            problem("CANNOT SHOW the key $fp for ${health.account()}: $why — telling the laptop")
            val refusal = health.refuseAsUnable(app)
            Thread { try { httpPost(url, refusal) } catch (_: Exception) {} }.start()
            return
        }
        val alias = aliasFor(health.chainId().toString(), health.account())
        val unconfirmed = !isConfirmed(prefs().getString(alias, null))
        say("PROOF asked: key $fp, account ${health.account()}")
        val refuse = { detail: String? ->
            say("did not show the key — telling the laptop")
            val r = health.refuse(detail, app)
            Thread { try { httpPost(url, r) } catch (_: Exception) {} }.start()
        }
        AlertDialog.Builder(this)
            .setTitle("Show that this phone holds the key?")
            .setMessage("The laptop asks this phone to show that it holds the key $fp of account ${health.account()} on chain ${health.chainId()}.\n\n" +
                "The key signs a one-time check value, not an operation: nothing goes to the chain, and nothing changes on it." +
                (if (unconfirmed) "\n\nThe laptop never confirmed this key's enrollment to this phone. Showing the key is how the laptop learns that the phone has it; the laptop may then hand the account's root to it." else ""))
            .setNegativeButton("Refuse") { _, _ -> refuse(null) }
            .setPositiveButton("Show the key") { _, _ -> safely { signHealth(health, alias, url, app, refuse) } }
            .setCancelable(false)
            .show()
    }

    private fun signHealth(health: HealthHandle, alias: String, url: String, app: FfiApp, refuse: (String?) -> Unit) {
        val digest = health.digestToSign()
        val priv = keyStore.getKey(alias, null) as PrivateKey
        val sig = Signature.getInstance("NONEwithECDSA").apply { initSign(priv) }
        val prompt = BiometricPrompt(this, ContextCompat.getMainExecutor(this), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                safely {
                    val s = result.cryptoObject!!.signature!!
                    s.update(digest)
                    // owner-core verifies the signature against the key the laptop named before the answer exists
                    val answer = health.finish(s.sign(), app)
                    // On this answer the laptop may make the key root, whatever becomes of its reply:
                    // from here on the key is one in use, never one to replace. Written before the POST.
                    val record = prefs().getString(alias, null)
                    if (!isConfirmed(record)) prefs().edit().putString(alias, JSONObject(record!!).put("state", "confirmed").toString()).commit()
                    Thread {
                        try {
                            val reply = httpPost(url, answer)
                            runOnUiThread { say("showed the key ${health.fingerprint()} and posted: ${reply.describe()}") }
                        } catch (e: Exception) { runOnUiThread { problem("POST failed: ${e.message}", UNREACHABLE) } }
                    }.start()
                }
            }
            override fun onAuthenticationError(code: Int, msg: CharSequence) {
                say("biometric error $code: $msg")
                refuse(msg.toString())
            }
            override fun onAuthenticationFailed() { say("biometric not recognised, try again") }
        })
        prompt.authenticate(
            BiometricPrompt.PromptInfo.Builder().setTitle("Show the key to the laptop")
                .setSubtitle("key ${health.fingerprint()}")
                .setNegativeButtonText("Refuse")
                .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG).build(),
            BiometricPrompt.CryptoObject(sig)
        )
    }

    /** A dialog the owner reads the fingerprint from while typing it on the laptop; it stays until dismissed. */
    private fun showFingerprint(fp: String, account: String) {
        AlertDialog.Builder(this)
            .setTitle("New key's fingerprint")
            .setMessage("$fp\n\nType at least its first two groups on the laptop when agent-signer asks (all four when in doubt). Account $account.")
            .setPositiveButton("Done", null)
            .setCancelable(false)
            .show()
    }

    private fun listEnrollments() {
        val all = prefs().all
        if (all.isEmpty()) { say("no enrolled accounts"); return }
        for ((alias, v) in all) {
            val e = JSONObject(v.toString())
            if (!isConfirmed(v.toString())) {
                val fp = if (e.has("x")) fingerprint(e.getString("x").removePrefix("0x"), e.getString("y").removePrefix("0x")) else "?"
                say("unconfirmed enrollment for ${e.getString("account")}: fingerprint $fp. The laptop did not confirm it to this phone, and may have it all the same: its handover asks this phone to show the key. The next enrollment of that account replaces it")
                if (e.has("x") && keyStore.containsAlias(alias)) showFingerprint(fp, e.getString("account"))
                continue
            }
            val present = if (keyStore.containsAlias(alias)) "" else " (KEY MISSING — biometric re-enrolled or key deleted)"
            say("enrolled: ${e.getString("label")} — account ${e.getString("account")} on chain ${e.getString("chainId")}, tier ${e.getString("tier")}$present\n  fingerprint ${fingerprint(e.getString("x").removePrefix("0x"), e.getString("y").removePrefix("0x"))}")
        }
    }

    private fun prefs() = getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** Records from before the pending state (0.0.3) have no `state` but carry the key: they were confirmed. */
    private fun isConfirmed(record: String?): Boolean {
        val e = JSONObject(record ?: return false)
        return e.optString("state") == "confirmed" || (!e.has("state") && e.has("x"))
    }
    private fun appInfo() = JSONObject().put("platform", "android").put("version", APP_VERSION).put("core", coreVersion())

    /** owner-core `fingerprint`: the first 100 bits of sha256(x ‖ y), base32, four groups of five. */
    private fun fingerprint(xHex: String, yHex: String): String {
        val h = sha256(xHex.hexToBytes() + yHex.hexToBytes())
        val alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"
        val sb = StringBuilder()
        var acc = 0; var bits = 0; var i = 0
        while (sb.length < 20) {
            if (bits < 5) { acc = (acc shl 8) or (h[i++].toInt() and 0xff); bits += 8 }
            bits -= 5
            sb.append(alphabet[(acc shr bits) and 31])
        }
        return sb.chunked(5).joinToString("-")
    }

    /**
     * The request is a few KiB; anything past 64 KiB is not ours. A try that does not reach the
     * laptop (the Wi-Fi of a phone just woken still joining, a network not ready) is made again,
     * for GET_RETRY_WINDOW_MS from the first; an answer from the laptop, whatever it is, is final.
     * The laptop serves the request to every fetch that carries the session's token, so a try made
     * again changes nothing there (docs/PHONE_SESSION.md).
     */
    private fun httpGet(url: String): ByteArray {
        val started = SystemClock.elapsedRealtime()
        while (true) {
            val c = (URL(url).openConnection() as HttpURLConnection).apply { connectTimeout = GET_CONNECT_MS; readTimeout = 10000; useCaches = false }
            try {
                val code = try {
                    c.responseCode
                } catch (e: java.io.IOException) {
                    if (SystemClock.elapsedRealtime() - started >= GET_RETRY_WINDOW_MS) throw e
                    runOnUiThread { say("the laptop did not answer yet (${e.javaClass.simpleName}); trying again") }
                    Thread.sleep(GET_RETRY_PAUSE_MS)
                    continue
                }
                require(code == 200) { "HTTP $code" }
                val body = c.inputStream.readNBytes(MAX_REQUEST_BYTES + 1)
                require(body.size <= MAX_REQUEST_BYTES) { "the request exceeds ${MAX_REQUEST_BYTES / 1024} KiB; refusing" }
                return body
            } finally { c.disconnect() }
        }
    }

    /**
     * Every answer of a session carries the MAC of the QR's secret (§3.3), so the laptop knows it comes
     * from the phone that scanned the QR. `readTimeout`: a sign response is answered at once; an
     * enrollment answer may be held while the owner confirms the fingerprint on the laptop.
     */
    private fun httpPost(url: String, body: ByteArray, readTimeoutMs: Int = 10000): Reply {
        val c = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"; doOutput = true; connectTimeout = 10000; readTimeout = readTimeoutMs
            setRequestProperty("Content-Type", "application/json")
            setRequestProperty(answerMacHeader(), answerMac(sessionSecret, body))
        }
        try {
            c.outputStream.use { it.write(body) }
            val code = c.responseCode
            val text = (if (code in 200..299) c.inputStream else c.errorStream)?.use { String(it.readNBytes(4096)) } ?: ""
            // only the laptop can write this: a bare 200 could come from any host in the path that dropped our POST
            return Reply(code, text, code == 200 && verifyConfirmation(sessionSecret, body, text))
        } finally { c.disconnect() }
    }

    /** The laptop's reply to a POST: `confirmed` when it is the confirmation MAC under the session's secret (§3.3). */
    private data class Reply(val code: Int, val text: String, val confirmed: Boolean) {
        fun describe() = when {
            confirmed -> "confirmed by the laptop"
            code == 200 -> "HTTP 200 without the laptop's confirmation — not the laptop's answer"
            else -> "HTTP $code: ${text.take(300)}"
        }
    }

    private fun sha256(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(b)
    private fun b64url(b: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(b)

    private fun deleteKey() {
        if (keyStore.containsAlias(ALIAS)) { keyStore.deleteEntry(ALIAS); say("key deleted") } else say("no key")
    }

    // ---- 6. deleting an enrollment on purpose (design §5.4, issue #40) -----------

    /** The owner picks which: every key this phone holds a record of, confirmed by the laptop or not. */
    private fun chooseEnrollmentToDelete() {
        val records = prefs().all.mapNotNull { (alias, v) -> JSONObject(v.toString()).takeIf { it.has("x") }?.let { alias to it } }
        if (records.isEmpty()) { say("no enrollments to delete"); return }
        val names = records.map { (_, e) ->
            "${e.getString("label")} — chain ${e.getString("chainId")}\n${e.getString("account")}\n" +
                fingerprint(e.getString("x").removePrefix("0x"), e.getString("y").removePrefix("0x"))
        }
        AlertDialog.Builder(this)
            .setTitle("Which enrollment?")
            .setItems(names.toTypedArray()) { _, i -> safely { askToDelete(records[i].first, records[i].second) } }
            .setNegativeButton("None", null)
            .show()
    }

    /**
     * Asked twice, in owner-core's words (the same on the iPhone, the same for a key the laptop
     * confirmed and one it did not), then the fingerprint. The phone cannot see whether the key
     * is root; the words send the owner to the laptop first.
     */
    private fun askToDelete(alias: String, e: JSONObject) {
        val xy = (e.getString("x").removePrefix("0x") + e.getString("y").removePrefix("0x")).hexToBytes()
        val words = deletionPrompt(e.getString("label"), e.getString("chainId").toULong(), e.getString("account"), xy)
        AlertDialog.Builder(this)
            .setTitle(words.title)
            .setMessage(words.warning)
            .setNegativeButton("Keep the key", null)
            .setPositiveButton("Delete…") { _, _ ->
                AlertDialog.Builder(this)
                    .setTitle(words.title)
                    .setMessage(words.second)
                    .setNegativeButton("Keep the key", null)
                    .setPositiveButton("Yes, delete") { _, _ -> safely { deleteAfterBiometric(alias, e, words.reason) } }
                    .setCancelable(false).show()
            }
            .setCancelable(false)
            .show()
    }

    private fun deleteAfterBiometric(alias: String, e: JSONObject, reason: String) {
        val fp = fingerprint(e.getString("x").removePrefix("0x"), e.getString("y").removePrefix("0x"))
        val prompt = BiometricPrompt(this, ContextCompat.getMainExecutor(this), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                safely {
                    // the key first: a record without its key says so on the list, a key without its record would say nothing
                    val keyGone = try {
                        if (keyStore.containsAlias(alias)) keyStore.deleteEntry(alias)
                        !keyStore.containsAlias(alias)
                    } catch (ex: Exception) { say("the Keystore refused: ${ex.message}"); false }
                    if (!keyGone) { problem("NOT deleted: the key $fp could not be removed from the Keystore; its record is kept and nothing changed"); return@safely }
                    if (prefs().edit().remove(alias).commit()) say("deleted the key $fp and its record (account ${e.getString("account")}, chain ${e.getString("chainId")})")
                    else problem("the key $fp is deleted, but its record could not be removed: the list shows it as KEY MISSING until it is")
                }
            }
            override fun onAuthenticationError(code: Int, msg: CharSequence) { say("not deleted: biometric error $code: $msg") }
            override fun onAuthenticationFailed() { say("biometric not recognised, try again") }
        })
        // no CryptoObject, unlike every other prompt here: nothing is signed, this is the owner's presence
        prompt.authenticate(
            BiometricPrompt.PromptInfo.Builder().setTitle(reason)
                .setSubtitle("account ${e.getString("account")}")
                .setNegativeButtonText("Keep the key")
                .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG).build()
        )
    }

    /** Whether the core was built to know the local test chain (`OWNER_CORE_FEATURES=ffi,test-chains`). */
    private fun developmentBuild() = coreVersion().contains("+test-chains")

    /** Development only: a local anvil is recreated on every run, so its accounts recur with new owners. */
    private fun deleteTestEnrollments() {
        // not from the button alone: a regular build runs none of this, whatever calls it
        if (!developmentBuild()) { problem("not a development build: nothing deleted. \"Delete an enrollment…\" deletes a key"); return }
        val gone = prefs().all.filter { JSONObject(it.value.toString()).getString("chainId") == "31337" }.keys
        if (gone.isEmpty()) { say("no test-chain enrollments"); return }
        val ed = prefs().edit()
        for (alias in gone) { if (keyStore.containsAlias(alias)) keyStore.deleteEntry(alias); ed.remove(alias) }
        ed.apply()
        say("deleted ${gone.size} test-chain enrollment(s) and their keys")
    }

    // ---- helpers -------------------------------------------------------------

    private fun filesDir(): File = (getExternalFilesDir(null) ?: filesDir).also { it.mkdirs() }

    private fun safely(block: () -> Unit) {
        try { block() } catch (e: Exception) { fail(e) }
    }

    /**
     * What went wrong, where the owner sees it (#215): in the text area as
     * before, and as a dialog, since the text area lies under the buttons and
     * after a scan nothing else on the screen changes.
     */
    private fun problem(line: String, hint: String = "") {
        say(line)
        if (isFinishing || isDestroyed) return
        AlertDialog.Builder(this).setTitle("That did not work").setMessage(line + hint).setPositiveButton("OK", null).show()
    }

    /** An exception as a [problem]. `session`: it came from a request to the laptop's session. */
    private fun fail(e: Exception, session: Boolean = false) {
        Log.e(TAG, "failed", e)
        problem("ERROR ${e::class.java.simpleName}: ${e.message}", if (session && e is java.io.IOException) UNREACHABLE else "")
    }

    private fun say(line: String) { out.append(line + "\n\n"); Log.i(TAG, line) }

    /** SEQUENCE { INTEGER r, INTEGER s } → (r, s). Minimal DER as the Keystore emits it. */
    private fun derToRs(der: ByteArray): Pair<BigInteger, BigInteger> {
        require(der[0] == 0x30.toByte()) { "not a DER sequence" }
        var i = 2
        if ((der[1].toInt() and 0x80) != 0) i = 2 + (der[1].toInt() and 0x7f)
        require(der[i] == 0x02.toByte()) { "r is not an INTEGER" }
        val rl = der[i + 1].toInt() and 0xff
        val r = BigInteger(1, der.copyOfRange(i + 2, i + 2 + rl))
        i += 2 + rl
        require(der[i] == 0x02.toByte()) { "s is not an INTEGER" }
        val sl = der[i + 1].toInt() and 0xff
        val s = BigInteger(1, der.copyOfRange(i + 2, i + 2 + sl))
        require(i + 2 + sl == der.size) { "trailing bytes in DER" }
        return Pair(r, s)
    }

    private fun BigInteger.hex32(): String = toString(16).padStart(64, '0').takeLast(64)
    private fun String.hexToBytes(): ByteArray = chunked(2).map { it.toInt(16).toByte() }.toByteArray()
}
