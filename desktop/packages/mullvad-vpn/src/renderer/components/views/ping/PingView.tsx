import { messages } from '../../../../shared/gettext';
import { PingResults, RouteSection, ToolPage } from '../../../features/tools/components';
import { usePing } from '../../../features/tools/hooks';

export function PingView() {
  const ping = usePing();
  const available = ping.support !== 'unsupported';

  return (
    <ToolPage
      title={messages.pgettext('tools-feature', 'Ping')}
      label={messages.pgettext('tools-feature', 'IP address or hostname')}
      invalidText={messages.pgettext('tools-feature', 'Enter an IP address or hostname.')}
      invalid={ping.invalid}
      text={ping.text}
      running={ping.running}
      available={available}
      startLabel={messages.pgettext('tools-feature', 'Ping')}
      stopLabel={messages.pgettext('tools-feature', 'Stop')}
      onEdit={ping.edit}
      onStart={ping.start}
      onStop={ping.stop}>
      <RouteSection
        routes={available && ping.route ? [ping.route] : []}
        finding={ping.running}
        unavailableText={available ? undefined : ping.unsupportedText}
      />
      {available && (ping.destination ?? ping.messageText) !== undefined && (
        <PingResults
          destination={ping.destination}
          probes={ping.probes}
          countsText={ping.countsText}
          averageText={ping.averageText}
          messageText={ping.messageText}
        />
      )}
    </ToolPage>
  );
}
