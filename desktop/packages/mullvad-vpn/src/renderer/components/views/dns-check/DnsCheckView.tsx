import { messages } from '../../../../shared/gettext';
import { DnsAnswers, RouteSection, ToolPage } from '../../../features/tools/components';
import { useDnsCheck } from '../../../features/tools/hooks';

export function DnsCheckView() {
  const check = useDnsCheck();
  const available = check.support !== 'unsupported';

  return (
    <ToolPage
      title={messages.pgettext('tools-feature', 'DNS check')}
      label={messages.pgettext('tools-feature', 'Domain name')}
      invalidText={messages.pgettext('tools-feature', 'Enter a domain name.')}
      invalid={check.invalid}
      text={check.text}
      running={check.running}
      available={available}
      // TRANSLATORS: Button that looks up the addresses of a domain name.
      startLabel={messages.pgettext('tools-feature', 'Check')}
      onEdit={check.edit}
      onStart={check.start}
      onStop={check.stop}>
      <RouteSection
        routes={available ? check.routes : []}
        finding={check.running}
        unavailableText={available ? undefined : check.unsupportedText}
      />
      {available && check.answers && (
        <DnsAnswers
          answers={check.answers}
          latencyText={check.latencyText}
          errorText={check.errorText}
        />
      )}
    </ToolPage>
  );
}
