import {
  DnsCheckAnswer,
  DnsCheckResult,
  ToolError,
  ToolRoute,
} from '../../../../shared/private-networks/types';
import { Observable } from '../../private-networks/utils/observable';
import { sameValue } from '../../private-networks/utils/same-value';
import { normalizeDomainName } from './domain-name';

export interface DnsCheckState {
  text: string;
  running: boolean;
  invalid: boolean;
  /** Empty when the daemon could not say anything. */
  answers?: DnsCheckAnswer[];
  error?: ToolError;
}

const initialState: DnsCheckState = { text: '', running: false, invalid: false };

/** One DNS check page. */
export class DnsCheckSession extends Observable<DnsCheckState> {
  private run = 0;

  public constructor(private runDnsCheck: (domain: string) => Promise<DnsCheckResult>) {
    super(initialState);
  }

  public edit = (text: string) => {
    const state = this.getState();
    if (!state.running && text !== state.text) {
      this.setState({ ...initialState, text });
    }
  };

  public start = async (): Promise<void> => {
    const { running, text } = this.getState();
    if (running) {
      return;
    }
    const domain = normalizeDomainName(text);
    if (domain === undefined) {
      this.setState({ ...initialState, text, invalid: true });
      return;
    }
    const run = ++this.run;
    this.setState({ ...initialState, text, running: true });
    const result = await this.runDnsCheck(domain).catch(
      (): DnsCheckResult => ({ type: 'error', error: 'failed' }),
    );
    if (run === this.run) {
      this.setState({
        ...initialState,
        text,
        ...(result.type === 'success'
          ? { answers: result.value }
          : { answers: [], error: result.error }),
      });
    }
  };

  public stop = () => {
    this.run += 1;
    this.setState({ ...this.getState(), running: false });
  };
}

export interface DnsRoute {
  route: ToolRoute;
  server?: string;
  /** Only when IPv4 and IPv6 were asked in different ways. */
  ipv6?: boolean;
}

/** One entry per way that a question went, which is usually the same for both questions. */
export function dnsRoutes(answers: DnsCheckAnswer[]): DnsRoute[] {
  const groups: DnsCheckAnswer[][] = [];
  for (const answer of answers) {
    const group = groups.find(
      ([first]) => first.server === answer.server && sameValue(first.route, answer.route),
    );
    if (group) {
      group.push(answer);
    } else {
      groups.push([answer]);
    }
  }
  return groups.map((group) => ({
    route: group[0].route,
    server: group[0].server,
    ipv6: groups.length > 1 && group.length === 1 ? group[0].ipv6 : undefined,
  }));
}

/** The slower of the questions that a server was asked. */
export function dnsLatency(answers: DnsCheckAnswer[]): number | undefined {
  const latencies = answers.filter(({ server }) => server).map(({ latencyMs }) => latencyMs);
  return latencies.length > 0 ? Math.max(...latencies) : undefined;
}
