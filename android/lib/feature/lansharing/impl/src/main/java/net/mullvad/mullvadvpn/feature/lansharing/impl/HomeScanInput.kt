package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.os.Handler
import android.os.Looper
import android.util.Size
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import net.mullvad.mullvadvpn.lib.common.compose.SecureScreenWhileInView
import net.mullvad.mullvadvpn.lib.common.compose.accessibilityDataSensitive
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun HomeScanInput(
    editor: HomeTunnelEditor.Import,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    SecureScreenWhileInView()
    var cameraFailed by remember { mutableStateOf(false) }
    HomeScanContent(
        text = scanText(editor, cameraFailed),
        scanning = editor.canScan && !cameraFailed,
        onClose = onClose,
        modifier = modifier,
    ) { pictureModifier ->
        HomeScanCamera(
            modifier = pictureModifier.accessibilityDataSensitive().testTag("home_tunnel_camera"),
            onDecoded = { onAction(HomeTunnelAction.ScannedCode(editor.requestId, it)) },
            onUnavailable = { cameraFailed = true },
        )
    }
}

@Composable
internal fun HomeScanContent(
    text: String,
    scanning: Boolean,
    onClose: () -> Unit,
    modifier: Modifier,
    picture: @Composable (Modifier) -> Unit,
) {
    Column(
        modifier = modifier.fillMaxWidth().padding(Dimens.sideMarginNew),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        Text(
            stringResource(R.string.home_tunnel_scan),
            style = MaterialTheme.typography.titleMedium,
        )
        ScreenDescription(
            text,
            Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            style = MaterialTheme.typography.bodyMedium,
            // Keeps the picture in place when a longer text comes.
            minLines = if (scanning) 2 else 1,
        )
        if (scanning) picture(Modifier.weight(1f).fillMaxWidth())
        PrimaryTextButton(
            modifier = Modifier.align(Alignment.CenterHorizontally).testTag("home_tunnel_cancel"),
            text = stringResource(android.R.string.cancel),
            onClick = onClose,
        )
    }
}

@Composable
private fun scanText(editor: HomeTunnelEditor.Import, cameraFailed: Boolean): String {
    val failure = editor.failure
    val scan = editor.scan
    return when {
        failure != null -> failure.text()
        scan != null -> stringResource(scanMessage(editor, cameraFailed), scan.read, scan.total)
        else -> stringResource(scanMessage(editor, cameraFailed))
    }
}

/** What the page says as long as nothing failed to import. */
internal fun scanMessage(editor: HomeTunnelEditor.Import, cameraFailed: Boolean): Int {
    val scan = editor.scan
    return when {
        editor.previewLoading && scan != null -> R.string.home_tunnel_scan_complete
        editor.previewLoading -> R.string.home_tunnel_reading
        cameraFailed -> R.string.home_tunnel_camera_unavailable
        scan == null -> R.string.home_tunnel_scan_help
        scan.differentLink -> R.string.home_tunnel_scan_different
        else -> R.string.home_tunnel_scan_next
    }
}

@Composable
private fun HomeScanCamera(
    modifier: Modifier,
    onDecoded: (String) -> Unit,
    onUnavailable: () -> Unit,
) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val decoded by rememberUpdatedState(onDecoded)
    val unavailable by rememberUpdatedState(onUnavailable)
    val view =
        remember(context) {
            PreviewView(context).apply {
                // Keep the preview on the window's composited (secure in release) surface.
                implementationMode = PreviewView.ImplementationMode.COMPATIBLE
                scaleType = PreviewView.ScaleType.FIT_CENTER
            }
        }
    AndroidView(factory = { view }, modifier = modifier)
    DisposableEffect(view, owner) {
        val camera = HomeScanCameraSession(view, owner, { decoded(it) }, { unavailable() })
        camera.start()
        onDispose { camera.close() }
    }
}

/** Amnezia's codes are dense, so they need more pixels than the camera would choose. */
private fun analysisResolution(): ResolutionSelector =
    ResolutionSelector.Builder()
        .setResolutionStrategy(
            ResolutionStrategy(
                Size(ANALYSIS_WIDTH, ANALYSIS_HEIGHT),
                ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
            )
        )
        .setResolutionFilter { sizes, _ -> largeEnoughFirst(sizes) }
        .build()

/** The camera sorts sizes by shape first. This moves those that are large enough to the front. */
internal fun largeEnoughFirst(sizes: List<Size>): List<Size> {
    val (large, small) =
        sizes.partition { it.width >= ANALYSIS_WIDTH && it.height >= ANALYSIS_HEIGHT }
    return large + small
}

private const val ANALYSIS_WIDTH = 1280
private const val ANALYSIS_HEIGHT = 720

/** Camera binding and delivery run on main; only the worker reads the borrowed image. */
private class HomeScanCameraSession(
    private val view: PreviewView,
    private val owner: LifecycleOwner,
    private val onDecoded: (String) -> Unit,
    private val onUnavailable: () -> Unit,
) : AutoCloseable {
    private val preview = Preview.Builder().build()
    private val analysis =
        ImageAnalysis.Builder()
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .setResolutionSelector(analysisResolution())
            .build()
    private val worker = Executors.newSingleThreadExecutor()
    private val delivery = Handler(Looper.getMainLooper())
    private val decoder = HomeQrDecoder()
    private val pending = AtomicBoolean()
    private var provider: ProcessCameraProvider? = null
    private var closed = false

    fun start() {
        preview.setSurfaceProvider(view.surfaceProvider)
        analysis.setAnalyzer(worker) { image ->
            image.use {
                if (!pending.get()) {
                    val plane = it.planes.first()
                    decoder
                        .decode(plane.buffer, plane.rowStride, it.width, it.height)
                        ?.let(::deliver)
                }
            }
        }
        val future = ProcessCameraProvider.getInstance(view.context)
        future.addListener(
            {
                if (!closed) {
                    try {
                        bind(future.get())
                    } catch (_: ExecutionException) {
                        onUnavailable()
                    } catch (_: IllegalArgumentException) {
                        onUnavailable()
                    } catch (_: SecurityException) {
                        onUnavailable()
                    }
                }
            },
            { delivery.post(it) },
        )
    }

    private fun bind(cameraProvider: ProcessCameraProvider) {
        provider = cameraProvider
        cameraProvider.bindToLifecycle(
            owner,
            CameraSelector.DEFAULT_BACK_CAMERA,
            preview,
            analysis,
        )
    }

    /** Reading goes on after a delivery, until the owner of this session closes it. */
    private fun deliver(text: String) {
        pending.set(true)
        delivery.post {
            if (!closed && owner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
                onDecoded(text)
            }
            pending.set(false)
        }
    }

    override fun close() {
        closed = true
        analysis.clearAnalyzer()
        provider?.unbind(preview, analysis)
        worker.shutdown()
    }
}
