import { useCallback } from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import useActions from '../../../lib/actionsHook';
import { IconButton } from '../../../lib/components';
import { View } from '../../../lib/components/view';
import { colors } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import { useCombinedRefs, useRefCallback, useStyledRef } from '../../../lib/utility-hooks';
import settingsImportActions from '../../../redux/settings-import/actions';
import { useSelector } from '../../../redux/store';
import { AppNavigationHeader } from '../..';
import { normalText } from '../../common-styles';
import { BackAction } from '../../keyboard-navigation';

const StyledTextArea = styled.textarea(normalText, {
  flex: 1,
  margin: '4px var(--page-margin-right) 24px var(--page-margin-left)',
  padding: '14px 16px',
  resize: 'none',
  color: colors.white,
  backgroundColor: colors.panel,
  border: `1px solid ${colors.edge}`,
  borderRadius: '16px',
  '&&:focus': {
    outline: `2px solid ${colors.hatYellow}`,
    outlineOffset: '-2px',
  },
});

export function SettingsTextImportView() {
  const { pop } = useHistory();

  const { saveSettingsImportForm } = useActions(settingsImportActions);
  // The textarea value is saved in redux to make it persistent when leaving the view.
  const initialValue = useSelector((state) => state.settingsImport.value);

  const textareaRef = useStyledRef<HTMLTextAreaElement>();
  const onTextareaLoad = useRefCallback((element?: HTMLTextAreaElement) => {
    if (element) {
      element.value = initialValue;
    }
  });

  const combinedTextAreaRef = useCombinedRefs(textareaRef, onTextareaLoad);

  const save = useCallback(() => {
    if (textareaRef.current?.value) {
      saveSettingsImportForm(textareaRef.current.value, true);
    }
    pop();
  }, [pop, saveSettingsImportForm, textareaRef]);

  // Also saved when the focus leaves the text, because there are other ways out than going back.
  const saveDraft = useCallback(() => {
    if (textareaRef.current) {
      saveSettingsImportForm(textareaRef.current.value, false);
    }
  }, [saveSettingsImportForm, textareaRef]);

  const back = useCallback(() => {
    saveDraft();
    pop();
  }, [pop, saveDraft]);

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={back}>
        <AppNavigationHeader
          title={
            // TRANSLATORS: Title label in navigation bar
            messages.pgettext('settings-import', 'Import via text')
          }
          titleVisible>
          <AppNavigationHeader.IconButton onClick={save} aria-label={messages.gettext('Save')}>
            <IconButton.Icon icon="checkmark" />
          </AppNavigationHeader.IconButton>
        </AppNavigationHeader>

        <StyledTextArea ref={combinedTextAreaRef} onBlur={saveDraft} />
      </BackAction>
    </View>
  );
}
