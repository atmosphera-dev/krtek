package net.mullvad.mullvadvpn.talpid;

import android.net.InetAddresses;
import android.os.Build;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructCmsghdr;
import android.system.StructMsghdr;
import android.system.StructTimeval;
import androidx.annotation.RequiresApi;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.FileDescriptor;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketException;
import java.net.SocketTimeoutException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;

/** One ordinary-UID transaction on the default network; never binds a network or protects a socket. */
final class HomeMatrixSocketProbe {
  private static final int TIMEOUT_MS = 5000;
  private static final int DNS_PORT = 53;
  private static final int ECHO_PORT = 18081;
  private static final int MAX_WIRE = 4096;
  private static final int IP_MTU_DISCOVER = 10;
  private static final int IPV6_MTU_DISCOVER = 23;
  private static final int PMTUDISC_DO = 2;
  // Linux UAPI values not exposed by android.system.OsConstants.
  private static final int PMTUDISC_PROBE = 3;
  private static final int IP_RECVERR = 11;
  private static final int IPV6_RECVERR = 25;
  private static final int MSG_ERRQUEUE = 0x2000;
  private static final int SO_EE_ORIGIN_ICMP = 2;
  private static final int SO_EE_ORIGIN_ICMP6 = 3;
  private static final int EXTENDED_ERROR_BYTES = 16;

  interface TcpOwner {
    void register(Socket socket) throws IOException;
  }

  private HomeMatrixSocketProbe() {}

  static Bundle run(Bundle command, FragmentedUdpProbe.SocketOwner udpOwner, TcpOwner tcpOwner) {
    Bundle result = new Bundle();
    byte[] payload = command.getByteArray("payload");
    int port = command.getInt("port");
    boolean stream = "home-matrix-dns-tcp".equals(command.getString("transport"));
    boolean pmtu = command.getBoolean("read_pmtu_error");
    if (payload == null || payload.length == 0 || payload.length >= MAX_WIRE
        || !(port == DNS_PORT || (!stream && port == ECHO_PORT))
        || (pmtu && (port != ECHO_PORT || Build.VERSION.SDK_INT < Build.VERSION_CODES.S))) {
      result.putString("outcome", "invalid");
      return result;
    }
    try {
      InetAddress address = InetAddresses.parseNumericAddress(command.getString("destination"));
      byte[] reply = stream ? tcp(address, payload, tcpOwner, result)
          : udp(address, port, payload, udpOwner, result, pmtu);
      result.putByteArray("reply", reply);
      result.putString("outcome", "reply");
    } catch (ErrnoException error) {
      result.putInt("errno", error.errno);
      result.putString("outcome", networkErrno(error.errno) && result.containsKey("socket_operation")
          ? "blocked" : "invalid");
    } catch (SocketTimeoutException | SocketException error) {
      result.putString("outcome", result.containsKey("socket_operation") ? "blocked" : "invalid");
    } catch (IOException error) {
      result.putString("outcome", "invalid");
    }
    return result;
  }

  private static byte[] tcp(InetAddress address, byte[] payload, TcpOwner owner, Bundle result)
      throws IOException {
    Socket socket = new Socket();
    owner.register(socket);
    result.putString("socket_operation", "connect");
    socket.connect(new InetSocketAddress(address, DNS_PORT), TIMEOUT_MS);
    result.putInt("local_port", socket.getLocalPort());
    socket.setSoTimeout(TIMEOUT_MS);
    result.putString("socket_operation", "send");
    DataOutputStream out = new DataOutputStream(socket.getOutputStream());
    out.writeShort(payload.length);
    out.write(payload);
    out.flush();
    result.putString("socket_operation", "receive");
    DataInputStream in = new DataInputStream(socket.getInputStream());
    int size = in.readUnsignedShort();
    if (size >= MAX_WIRE) throw new IOException("DNS frame exceeds fixture limit");
    byte[] reply = new byte[size];
    in.readFully(reply);
    return reply;
  }

  private static byte[] udp(InetAddress address, int port, byte[] payload,
      FragmentedUdpProbe.SocketOwner owner, Bundle result, boolean pmtu)
      throws ErrnoException, IOException {
    boolean ipv4 = address.getAddress().length == 4;
    int level = ipv4 ? OsConstants.IPPROTO_IP : OsConstants.IPPROTO_IPV6;
    int errorOption = ipv4 ? IP_RECVERR : IPV6_RECVERR;
    FileDescriptor socket = Os.socket(ipv4 ? OsConstants.AF_INET : OsConstants.AF_INET6,
        OsConstants.SOCK_DGRAM, OsConstants.IPPROTO_UDP);
    owner.register(socket);
    // The oversized probe must reach the tunnel, even if a previous row cached the path MTU.
    Os.setsockoptInt(socket, level, ipv4 ? IP_MTU_DISCOVER : IPV6_MTU_DISCOVER,
        pmtu ? PMTUDISC_PROBE : PMTUDISC_DO);
    if (pmtu) Os.setsockoptInt(socket, level, errorOption, 1);
    Os.setsockoptTimeval(socket, OsConstants.SOL_SOCKET, OsConstants.SO_RCVTIMEO,
        StructTimeval.fromMillis(TIMEOUT_MS));
    Os.setsockoptTimeval(socket, OsConstants.SOL_SOCKET, OsConstants.SO_SNDTIMEO,
        StructTimeval.fromMillis(TIMEOUT_MS));
    result.putString("socket_operation", "connect");
    Os.connect(socket, address, port);
    result.putInt("local_port", ((InetSocketAddress) Os.getsockname(socket)).getPort());
    result.putString("socket_operation", "send");
    if (Os.sendto(socket, payload, 0, payload.length, 0, address, port) != payload.length) {
      throw new IOException("Short datagram send");
    }
    result.putString("socket_operation", "receive");
    byte[] reply = new byte[MAX_WIRE];
    int size;
    try {
      size = Os.recvfrom(socket, reply, 0, reply.length, OsConstants.MSG_TRUNC,
          new InetSocketAddress(0));
    } catch (ErrnoException error) {
      if (pmtu && error.errno == OsConstants.EMSGSIZE && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        readPmtuError(socket, level, errorOption, result);
      }
      throw error;
    }
    if (size >= MAX_WIRE) throw new IOException("Datagram exceeds fixture limit");
    return Arrays.copyOf(reply, size);
  }

  @RequiresApi(Build.VERSION_CODES.S)
  private static void readPmtuError(FileDescriptor socket, int level, int option, Bundle result)
      throws ErrnoException, IOException {
    StructMsghdr message = new StructMsghdr(null, new ByteBuffer[] {ByteBuffer.allocate(MAX_WIRE)},
        null, 0);
    Os.recvmsg(socket, message, MSG_ERRQUEUE);
    if ((message.msg_flags & OsConstants.MSG_CTRUNC) != 0 || message.msg_control == null) {
      throw new IOException("Missing complete PMTU ancillary data");
    }
    for (StructCmsghdr control : message.msg_control) {
      if (control.cmsg_level != level || control.cmsg_type != option
          || control.cmsg_data.length < EXTENDED_ERROR_BYTES) continue;
      // linux/errqueue.h: sock_extended_err, with ee_info carrying the reported path MTU.
      ByteBuffer data = ByteBuffer.wrap(control.cmsg_data).order(ByteOrder.nativeOrder());
      int errno = data.getInt();
      int origin = Byte.toUnsignedInt(data.get());
      int type = Byte.toUnsignedInt(data.get());
      int code = Byte.toUnsignedInt(data.get());
      data.get(); // ee_pad
      int mtu = data.getInt();
      int icmpOrigin = option == IP_RECVERR ? SO_EE_ORIGIN_ICMP : SO_EE_ORIGIN_ICMP6;
      if (errno == OsConstants.EMSGSIZE && origin == icmpOrigin) {
        result.putInt("icmp_type", type);
        result.putInt("icmp_code", code);
        result.putInt("mtu", mtu);
        return;
      }
    }
    throw new IOException("No ICMP PMTU error for the connected UDP socket");
  }

  private static boolean networkErrno(int errno) {
    return errno == OsConstants.EAGAIN || errno == OsConstants.ETIMEDOUT
        || errno == OsConstants.ENETUNREACH || errno == OsConstants.EHOSTUNREACH
        || errno == OsConstants.EACCES || errno == OsConstants.EPERM
        || errno == OsConstants.ECONNREFUSED || errno == OsConstants.EMSGSIZE;
  }
}
