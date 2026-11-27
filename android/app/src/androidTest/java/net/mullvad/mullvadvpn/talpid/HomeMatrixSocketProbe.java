package net.mullvad.mullvadvpn.talpid;

import android.net.InetAddresses;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructTimeval;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.FileDescriptor;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketException;
import java.net.SocketTimeoutException;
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

  interface TcpOwner {
    void register(Socket socket) throws IOException;
  }

  private HomeMatrixSocketProbe() {}

  static Bundle run(Bundle command, FragmentedUdpProbe.SocketOwner udpOwner, TcpOwner tcpOwner) {
    Bundle result = new Bundle();
    byte[] payload = command.getByteArray("payload");
    int port = command.getInt("port");
    boolean stream = "home-matrix-dns-tcp".equals(command.getString("transport"));
    if (payload == null || payload.length == 0 || payload.length >= MAX_WIRE
        || !(port == DNS_PORT || (!stream && port == ECHO_PORT))) {
      result.putString("outcome", "invalid");
      return result;
    }
    try {
      InetAddress address = InetAddresses.parseNumericAddress(command.getString("destination"));
      byte[] reply = stream ? tcp(address, payload, tcpOwner, result)
          : udp(address, port, payload, udpOwner, result);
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
      FragmentedUdpProbe.SocketOwner owner, Bundle result) throws ErrnoException, IOException {
    boolean ipv4 = address.getAddress().length == 4;
    FileDescriptor socket = Os.socket(ipv4 ? OsConstants.AF_INET : OsConstants.AF_INET6,
        OsConstants.SOCK_DGRAM, OsConstants.IPPROTO_UDP);
    owner.register(socket);
    Os.setsockoptInt(socket, ipv4 ? OsConstants.IPPROTO_IP : OsConstants.IPPROTO_IPV6,
        ipv4 ? IP_MTU_DISCOVER : IPV6_MTU_DISCOVER, PMTUDISC_DO);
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
    int size = Os.recvfrom(socket, reply, 0, reply.length, OsConstants.MSG_TRUNC,
        new InetSocketAddress(0));
    if (size >= MAX_WIRE) throw new IOException("Datagram exceeds fixture limit");
    return Arrays.copyOf(reply, size);
  }

  private static boolean networkErrno(int errno) {
    return errno == OsConstants.EAGAIN || errno == OsConstants.ETIMEDOUT
        || errno == OsConstants.ENETUNREACH || errno == OsConstants.EHOSTUNREACH
        || errno == OsConstants.EACCES || errno == OsConstants.EPERM
        || errno == OsConstants.ECONNREFUSED || errno == OsConstants.EMSGSIZE;
  }
}
