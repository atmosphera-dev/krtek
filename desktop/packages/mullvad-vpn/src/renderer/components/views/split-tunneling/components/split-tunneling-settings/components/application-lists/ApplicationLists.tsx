import { Flex } from '../../../../../../../lib/components';
import Accordion from '../../../../../../Accordion';
import { useHasNonSplitApplications } from '../../hooks';
import { NonSplitApplicationSection, SplitApplicationSection } from './components';

export function ApplicationLists() {
  const hasNonSplitApplications = useHasNonSplitApplications();

  return (
    <Flex flexDirection="column" gap="medium">
      {/* Always there, so that the list below stays in place when the first app is excluded. */}
      <SplitApplicationSection />
      <Accordion expanded={hasNonSplitApplications}>
        <NonSplitApplicationSection />
      </Accordion>
    </Flex>
  );
}
