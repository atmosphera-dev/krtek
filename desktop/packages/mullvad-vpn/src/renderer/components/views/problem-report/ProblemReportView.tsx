import { ChangeEvent, useCallback, useMemo, useRef, useState } from 'react';

import { urls } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import log from '../../../../shared/logging';
import { createSupportIssue, SupportIssue } from '../../../../shared/support-issue';
import { getDownloadUrl } from '../../../../shared/version';
import { useAppContext } from '../../../context';
import { usePushAppUpgrade } from '../../../history/hooks';
import useActions from '../../../lib/actionsHook';
import { Button } from '../../../lib/components';
import { FlexColumn } from '../../../lib/components/flex-column';
import { View } from '../../../lib/components/view';
import { useHistory } from '../../../lib/history';
import { useSelector } from '../../../redux/store';
import support from '../../../redux/support/actions';
import { isPlatform } from '../../../utils';
import { AppNavigationHeader } from '../..';
import { BackAction } from '../../keyboard-navigation';
import { StyledForm, StyledFormMessageRow, StyledMessageInput } from '../../ProblemReportStyles';
import { HeaderSubTitle, HeaderTitle } from '../../SettingsHeader';
import { StatusDialog } from '../../status-dialog';

// Problems are reported as public GitHub issues, as in the Android app. The user writes a
// description, reviews the exact text and opens it in the browser. Nothing is sent by the app.
export function ProblemReportView() {
  const { pop } = useHistory();
  const { saveReportForm } = useActions(support);
  const message = useSelector((state) => state.support.message);
  const [reviewing, setReviewing] = useState(false);

  const setMessage = useCallback(
    (message: string) => saveReportForm({ message }),
    [saveReportForm],
  );
  const review = useCallback(() => setReviewing(true), []);
  const edit = useCallback(() => setReviewing(false), []);

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={reviewing ? edit : pop}>
        <AppNavigationHeader
          title={
            // TRANSLATORS: Title label in navigation bar
            messages.pgettext('support-view', 'Report a problem')
          }
        />
        <View.Content>
          <View.Container horizontalMargin="medium" flexDirection="column" flexGrow={1}>
            {reviewing ? (
              <Review message={message} onEdit={edit} />
            ) : (
              <Editor message={message} setMessage={setMessage} onReview={review} />
            )}
            <OutdatedVersionWarningDialog />
          </View.Container>
        </View.Content>
      </BackAction>
    </View>
  );
}

interface EditorProps {
  message: string;
  setMessage: (message: string) => void;
  onReview: () => void;
}

function Editor({ message, setMessage, onReview }: EditorProps) {
  const { viewLog } = useAppContext();
  const { collectLog } = useCollectLog();

  const [disableActions, setDisableActions] = useState(false);

  const onViewLog = useCallback(async () => {
    setDisableActions(true);

    try {
      const reportId = await collectLog();
      await viewLog(reportId);
    } catch {
      // TODO: handle error
      console.error('Error collecting or viewing log');
    }

    setDisableActions(false);
  }, [collectLog, viewLog]);

  const onChangeDescription = useCallback(
    (event: ChangeEvent<HTMLTextAreaElement>) => {
      setMessage(event.target.value);
    },
    [setMessage],
  );

  const isValid = message.trim().length > 0;

  return (
    <FlexColumn flexGrow={1} gap="medium">
      <FlexColumn gap="small">
        <HeaderTitle>{messages.pgettext('support-view', 'Report a problem')}</HeaderTitle>
        <PublicIssueNotice />
        <HeaderSubTitle>
          {messages.pgettext(
            'support-view',
            'No logs or account data are attached automatically. Review logs before you choose to share them.',
          )}
        </HeaderSubTitle>
      </FlexColumn>
      <StyledForm>
        <StyledFormMessageRow>
          <StyledMessageInput
            aria-label={messages.pgettext('support-view', 'What happened?')}
            placeholder={messages.pgettext('support-view', 'What happened?')}
            defaultValue={message}
            onChange={onChangeDescription}
          />
        </StyledFormMessageRow>
      </StyledForm>
      <FlexColumn gap="medium">
        <Button
          onClick={onViewLog}
          disabled={disableActions}
          aria-description={messages.pgettext('accessibility', 'Opens externally')}>
          <Button.Text>
            {
              // TRANSLATORS: Button label for opening app logs.
              messages.pgettext('support-view', 'View app logs')
            }
          </Button.Text>
          <Button.Icon icon="external" />
        </Button>
        <Button color="success" disabled={!isValid || disableActions} onClick={onReview}>
          <Button.Text>
            {
              // TRANSLATORS: Button label for showing the complete text of the problem report
              // TRANSLATORS: before it is opened in the browser.
              messages.pgettext('support-view', 'Review issue')
            }
          </Button.Text>
        </Button>
      </FlexColumn>
    </FlexColumn>
  );
}

interface ReviewProps {
  message: string;
  onEdit: () => void;
}

function Review({ message, onEdit }: ReviewProps) {
  const { openUrl } = useAppContext();
  const appVersion = useSelector((state) => state.version.current);

  const issue: SupportIssue = useMemo(
    () =>
      createSupportIssue(messages.pgettext('support-view', 'Report a problem'), message, {
        appVersion,
        platform: window.env.platform,
      }),
    [appVersion, message],
  );

  const openIssue = useCallback(
    () => openUrl(issue.prefilledUrl ?? urls.newIssue),
    [issue.prefilledUrl, openUrl],
  );

  const copyIssue = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(issue.body);
    } catch (e) {
      const error = e as Error;
      log.error(`Failed to copy to clipboard: ${error.message}`);
    }
  }, [issue.body]);

  return (
    <FlexColumn flexGrow={1} gap="medium">
      <FlexColumn gap="small">
        <HeaderTitle>{messages.pgettext('support-view', 'Issue review')}</HeaderTitle>
        <PublicIssueNotice />
        {issue.prefilledUrl === undefined && (
          <HeaderSubTitle>
            {messages.pgettext(
              'support-view',
              'Copy the complete text, open GitHub, then paste it into a new issue.',
            )}
          </HeaderSubTitle>
        )}
      </FlexColumn>
      <StyledForm>
        <StyledFormMessageRow>
          <StyledMessageInput aria-label={issue.title} value={issue.body} readOnly />
        </StyledFormMessageRow>
      </StyledForm>
      <FlexColumn gap="medium">
        <Button onClick={onEdit}>
          <Button.Text>
            {
              // TRANSLATORS: Button text to go back from the review and edit the problem report.
              messages.pgettext('support-view', 'Edit message')
            }
          </Button.Text>
        </Button>
        <Button onClick={copyIssue}>
          <Button.Text>
            {
              // TRANSLATORS: Button label for copying the complete text of the problem report.
              messages.pgettext('support-view', 'Copy issue text')
            }
          </Button.Text>
        </Button>
        <Button
          color="success"
          onClick={openIssue}
          aria-description={messages.pgettext('accessibility', 'Opens externally')}>
          <Button.Text>
            {
              // TRANSLATORS: Button label for opening the problem report in the browser, where the
              // TRANSLATORS: user submits it.
              messages.pgettext('support-view', 'Open GitHub issue')
            }
          </Button.Text>
          <Button.Icon icon="external" />
        </Button>
      </FlexColumn>
    </FlexColumn>
  );
}

function PublicIssueNotice() {
  return (
    <HeaderSubTitle>
      {messages.pgettext(
        'support-view',
        'Krtek support uses public GitHub issues. Opening the link shares the reviewed text with your browser and GitHub. Never include your account number.',
      )}
    </HeaderSubTitle>
  );
}

function OutdatedVersionWarningDialog() {
  const { pop } = useHistory();
  const { openUrl } = useAppContext();

  const isOffline = useSelector((state) => state.connection.isBlocked);
  const suggestedIsBeta = useSelector((state) => state.version.suggestedIsBeta ?? false);
  const outdatedVersion = useSelector((state) => !!state.version.suggestedUpgrade);
  const pushAppUpgrade = usePushAppUpgrade();

  const { location } = useHistory();
  const { state } = location;
  const hasSuppressOutdatedVersionWarning = state?.options?.some(
    (option) => option.type === 'suppress-outdated-version-warning',
  );
  const showOutdatedVersionWarningInitial = outdatedVersion && !hasSuppressOutdatedVersionWarning;

  const [showOutdatedVersionWarning, setShowOutdatedVersionWarning] = useState(
    showOutdatedVersionWarningInitial,
  );

  const openDownloadLink = useCallback(async () => {
    await openUrl(getDownloadUrl(suggestedIsBeta));
  }, [openUrl, suggestedIsBeta]);

  const isLinux = isPlatform('linux');
  const upgradeAction = useCallback(async () => {
    if (isLinux) {
      await openDownloadLink();
    } else {
      setShowOutdatedVersionWarning(false);
      pushAppUpgrade();
    }
  }, [isLinux, openDownloadLink, pushAppUpgrade]);

  const outdatedVersionCancel = useCallback(() => {
    setShowOutdatedVersionWarning(false);
    pop();
  }, [pop]);

  const message = messages.pgettext(
    'support-view',
    'You are using an old version of the app. Please upgrade and see if the problem still exists before sending a report.',
  );

  const disabled = isLinux && isOffline;

  return (
    <StatusDialog
      variant="warning"
      open={showOutdatedVersionWarning}
      onOpenChange={setShowOutdatedVersionWarning}>
      <StatusDialog.Text>{message}</StatusDialog.Text>
      <StatusDialog.ButtonGroup>
        <StatusDialog.Button
          color="success"
          disabled={disabled}
          onClick={upgradeAction}
          aria-description={messages.pgettext('accessibility', 'Opens externally')}>
          <StatusDialog.Button.Text>
            {
              // TRANSLATORS: Button label for updating the app to the latest version.
              messages.pgettext('support-view', 'Update app')
            }
          </StatusDialog.Button.Text>
          {isLinux && <StatusDialog.Button.Icon icon="external" />}
        </StatusDialog.Button>
        <StatusDialog.CloseButton color="destructive">
          <StatusDialog.CloseButton.Text>
            {
              // TRANSLATORS: Button label for continuing problem report submission with an outdated app version.
              messages.pgettext('support-view', 'Continue anyway')
            }
          </StatusDialog.CloseButton.Text>
        </StatusDialog.CloseButton>
        <StatusDialog.Button onClick={outdatedVersionCancel}>
          <StatusDialog.Button.Text>{messages.gettext('Cancel')}</StatusDialog.Button.Text>
        </StatusDialog.Button>
      </StatusDialog.ButtonGroup>
    </StatusDialog>
  );
}

const useCollectLog = () => {
  const { collectProblemReport } = useAppContext();
  const accountHistory = useSelector((state) => state.account.accountHistory);

  const collectLogPromise = useRef<Promise<string>>(undefined);

  const collectLog = useCallback(async (): Promise<string> => {
    if (collectLogPromise.current) {
      return collectLogPromise.current;
    } else {
      const collectPromise = collectProblemReport(accountHistory);
      // save promise to prevent subsequent requests
      collectLogPromise.current = collectPromise;

      try {
        const reportId = await collectPromise;
        return reportId;
      } catch (error) {
        collectLogPromise.current = undefined;
        throw error;
      }
    }
  }, [accountHistory, collectProblemReport]);

  return { collectLog };
};
