package net.mullvad.mullvadvpn.lib.grpc.mapper

import com.squareup.wire.GrpcException
import com.squareup.wire.GrpcStatus
import io.mockk.every
import io.mockk.mockk
import java.io.IOException
import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.model.DeleteHomeTunnelError
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import org.junit.jupiter.api.Test

class LocalNetworkAccessErrorMapperTest {
    @Test
    fun `should distinguish split DNS refusal from stale and incomplete deletion`() {
        val cases =
            mapOf(
                GrpcStatus.ABORTED to DeleteHomeTunnelError.Conflict,
                GrpcStatus.FAILED_PRECONDITION to DeleteHomeTunnelError.InUseBySplitDns,
                GrpcStatus.INTERNAL to DeleteHomeTunnelError.Unknown,
                GrpcStatus.UNAVAILABLE to DeleteHomeTunnelError.Unknown,
            )
        cases.forEach { (code, expected) ->
            val failure = mockk<GrpcException> { every { grpcStatus } returns code }
            assertEquals(expected, failure.toDeleteHomeTunnelError())
        }
    }

    @Test
    fun `should distinguish conflicts and invalid input from transport failures`() {
        val conflict = mockk<GrpcException> { every { grpcStatus } returns GrpcStatus.ABORTED }
        val invalid =
            mockk<GrpcException> { every { grpcStatus } returns GrpcStatus.INVALID_ARGUMENT }
        assertEquals(SetLocalNetworkAccessError.Conflict, conflict.toSetLocalNetworkAccessError())
        assertEquals(SetLocalNetworkAccessError.Invalid, invalid.toSetLocalNetworkAccessError())
        assertEquals(
            SetLocalNetworkAccessError.Invalid,
            IllegalArgumentException().toSetLocalNetworkAccessError(),
        )
        val transport = IOException("transport error")
        assertEquals(
            SetLocalNetworkAccessError.Unknown(transport),
            transport.toSetLocalNetworkAccessError(),
        )
    }
}
