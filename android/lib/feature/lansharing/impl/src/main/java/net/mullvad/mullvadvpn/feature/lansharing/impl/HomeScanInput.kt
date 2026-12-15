package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.os.Handler
import android.os.Looper
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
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
    val failure = editor.failure
    Column(
        modifier = modifier.fillMaxWidth().padding(Dimens.sideMarginNew),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        Text(
            stringResource(R.string.home_tunnel_scan),
            style = MaterialTheme.typography.titleMedium,
        )
        val bodyStyle = MaterialTheme.typography.bodyMedium
        when {
            editor.previewLoading ->
                ScreenDescription(stringResource(R.string.home_tunnel_reading), style = bodyStyle)
            failure != null ->
                ScreenDescription(stringResource(failure.message()), style = bodyStyle)
            cameraFailed ->
                ScreenDescription(
                    stringResource(R.string.home_tunnel_camera_unavailable),
                    style = bodyStyle,
                )
            else -> {
                ScreenDescription(stringResource(R.string.home_tunnel_scan_help), style = bodyStyle)
                HomeScanCamera(
                    modifier = Modifier.weight(1f).fillMaxWidth().accessibilityDataSensitive(),
                    onDecoded = { onAction(HomeTunnelAction.PreviewText(editor.requestId, it)) },
                    onUnavailable = { cameraFailed = true },
                )
            }
        }
        PrimaryTextButton(
            modifier = Modifier.align(Alignment.CenterHorizontally).testTag("home_tunnel_cancel"),
            text = stringResource(android.R.string.cancel),
            onClick = onClose,
        )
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

    private fun deliver(text: String) {
        pending.set(true)
        delivery.post {
            when {
                closed -> Unit
                owner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) -> {
                    analysis.clearAnalyzer()
                    onDecoded(text)
                }
                else -> pending.set(false)
            }
        }
    }

    override fun close() {
        closed = true
        analysis.clearAnalyzer()
        provider?.unbind(preview, analysis)
        worker.shutdown()
    }
}
