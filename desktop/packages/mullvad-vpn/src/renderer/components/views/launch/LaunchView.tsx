import { Flex } from '../../../lib/components';
import { View } from '../../../lib/components/view';
import { Footer, StatusText } from './components';

export function LaunchView() {
  return (
    <View backgroundColor="darkBlue">
      <View.Container flexDirection="column" horizontalMargin="medium" flexGrow={1}>
        <Flex
          flexDirection="column"
          flexGrow={1}
          margin={{ vertical: 'large' }}
          alignItems="center"
          justifyContent="center"
          gap="medium">
          <StatusText />
        </Flex>
        <Flex margin={{ vertical: 'large' }}>
          <Footer />
        </Flex>
      </View.Container>
    </View>
  );
}
