import { execFile } from 'child_process';

import { normalizeAddress } from '../../shared/private-networks/cidr';
import { PingProbe } from '../../shared/private-networks/types';

const PROCESS_TIMEOUT = 4000;

interface PingCommand {
  file: string;
  args: string[];
}

/** One echo request that waits two seconds for its reply. */
export function pingCommand(address: string, platform: NodeJS.Platform): PingCommand {
  const ipv6 = address.includes(':');
  switch (platform) {
    case 'win32':
      return { file: 'ping', args: ['-n', '1', '-w', '2000', address] };
    case 'darwin':
      // ping6 can't limit the wait, so the process timeout ends it.
      return ipv6
        ? { file: 'ping6', args: ['-c', '1', address] }
        : { file: 'ping', args: ['-c', '1', '-t', '2', address] };
    default:
      return { file: 'ping', args: ['-c', '1', '-W', '2', address] };
  }
}

export function parsePingOutput(succeeded: boolean, output: string): PingProbe {
  // Windows translates the word before the time.
  const latency = output.match(/[=<]\s*(\d+(?:\.\d+)?)\s*ms/)?.[1];
  if (succeeded && latency !== undefined) {
    return { outcome: 'reply', sent: true, latencyMs: Number(latency) };
  }
  // Windows translates its counts as well: "Gesendet = 1, Empfangen = 0, Verloren = 1".
  const sent = /\b1 packets? transmitted\b|= 1\b[^=\d]+= \d+\b[^=\d]+= \d+\b/.test(output);
  // It also counts a router's refusal as a reply, only without a time.
  const unreachable =
    succeeded || /unreachable|not permitted|no route|network is down/i.test(output);
  return { outcome: unreachable || !sent ? 'unreachable' : 'timeout', sent };
}

export function ping(target: string): Promise<PingProbe> {
  // Only a numeric address may reach the command line.
  const address = normalizeAddress(target);
  if (address === undefined) {
    return Promise.resolve({ outcome: 'unreachable', sent: false });
  }
  const { file, args } = pingCommand(address, process.platform);
  const options = {
    env: { ...process.env, LC_ALL: 'C' },
    timeout: PROCESS_TIMEOUT,
    windowsHide: true,
  };
  return new Promise((resolve) => {
    execFile(file, args, options, (error, stdout, stderr) => {
      resolve(
        error?.killed
          ? { outcome: 'timeout', sent: false }
          : parsePingOutput(error === null, `${stdout}\n${stderr}`),
      );
    });
  });
}
