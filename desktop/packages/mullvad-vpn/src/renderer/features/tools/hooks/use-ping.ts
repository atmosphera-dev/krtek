import { useEffect, useState } from 'react';

import { useAppContext } from '../../../context';
import { useSelector } from '../../../redux/store';
import { useObservable } from '../../private-networks/hooks/use-observable';
import { PingSession, summarizeProbes } from '../utils/ping-session';
import {
  pingAverageText,
  pingCountsText,
  pingMessageText,
  pingProbeText,
  routeDetails,
  routeTitle,
  toolUnsupportedText,
} from '../utils/texts';

/** The Ping page. Leaving it stops a running ping. */
export function usePing() {
  const { tools } = useAppContext();
  const support = useSelector((state) => state.privateNetworks.support.ping);
  const locale = useSelector((state) => state.userInterface.locale);
  const [session] = useState(() => new PingSession(tools));
  const { text, running, invalid, destination, route, probes, message } = useObservable(session);

  useEffect(() => session.stop, [session]);

  const summary = summarizeProbes(probes);

  return {
    /** `unsupported` is normal for now: dim the field and show `unsupportedText`. */
    support,
    unsupportedText: toolUnsupportedText(),
    text,
    running,
    invalid,
    route: route && { kind: route.kind, title: routeTitle(route), details: routeDetails(route) },
    destination,
    probes: probes.map((probe) => pingProbeText(probe, locale)),
    /** Only when the ping has ended. */
    countsText: destination && !running ? pingCountsText(summary) : undefined,
    averageText: destination && !running ? pingAverageText(summary, locale) : undefined,
    messageText: message && pingMessageText(message),
    edit: session.edit,
    start: session.start,
    stop: session.stop,
  };
}
