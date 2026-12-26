import { useEffect, useState } from 'react';

import { useAppContext } from '../../../context';
import { useSelector } from '../../../redux/store';
import { useObservable } from '../../private-networks/hooks/use-observable';
import { DnsCheckSession, dnsLatency, dnsRoutes } from '../utils/dns-check-session';
import {
  dnsFamilyText,
  dnsServerText,
  dnsStatusDetail,
  dnsStatusText,
  dnsUnavailableText,
  millisecondsText,
  routeDetails,
  routeTitle,
  toolUnsupportedText,
} from '../utils/texts';

/** The DNS check page. */
export function useDnsCheck() {
  const { tools } = useAppContext();
  const support = useSelector((state) => state.privateNetworks.support.dnsCheck);
  const locale = useSelector((state) => state.userInterface.locale);
  const [session] = useState(() => new DnsCheckSession(tools.runDnsCheck));
  const { text, running, invalid, answers, error } = useObservable(session);

  useEffect(() => session.stop, [session]);

  const latency = answers && dnsLatency(answers);

  return {
    /** `unsupported` is normal for now: dim the field and show `unsupportedText`. */
    support,
    unsupportedText: toolUnsupportedText(),
    text,
    running,
    invalid,
    routes: dnsRoutes(answers ?? []).map((entry) => ({
      kind: entry.route.kind,
      title: routeTitle(entry.route),
      familyText: entry.ipv6 === undefined ? undefined : dnsFamilyText(entry.ipv6),
      details: routeDetails(entry.route),
      server: { text: dnsServerText(entry), known: entry.server !== undefined },
    })),
    answers: answers?.map((answer) => ({
      familyText: dnsFamilyText(answer.ipv6),
      statusText: dnsStatusText(answer),
      succeeded: answer.responseCode === 0,
      detailText: dnsStatusDetail(answer),
      addresses: answer.addresses,
      /** Show "No records". */
      isEmpty: answer.responseCode === 0 && answer.addresses.length === 0,
    })),
    latencyText: latency === undefined ? undefined : millisecondsText(latency, locale),
    /** The check ended without any answer to show. */
    errorText:
      answers?.length === 0
        ? error === 'unsupported'
          ? toolUnsupportedText()
          : dnsUnavailableText()
        : undefined,
    edit: session.edit,
    start: session.start,
    stop: session.stop,
  };
}
