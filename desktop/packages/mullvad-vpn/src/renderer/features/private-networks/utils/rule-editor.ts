import {
  ConnectedWifi,
  LocalNetworkAccess,
  LocalRule,
  WifiUnknownReason,
} from '../../../../shared/private-networks/types';
import { Observable } from './observable';
import { createRow } from './rows';
import { fillWifiName, newRuleDraft, RuleDraft, ruleDraftFrom, sameRuleDraft } from './rule-draft';
import { sameValue } from './same-value';
import { WifiRequestProblem } from './texts';

export interface RuleEditorState {
  draft: RuleDraft;
  /** What the editor opened with. */
  baseline: RuleDraft;
  /** The rule as the user was shown it. Only replaced by a newer one that they were told about. */
  original?: LocalRule;
  waitingForWifi: boolean;
  wifiProblem?: WifiRequestProblem;
}

// Long enough for a slow answer before saying that the name can be typed in.
const WIFI_DEADLINE = 5000;

/** One open rule editor, including a "Use connected Wi-Fi" that waits for its answer. */
export class RuleEditor extends Observable<RuleEditorState> {
  private deadline?: ReturnType<typeof setTimeout>;

  public constructor(original?: LocalRule) {
    const draft = original ? ruleDraftFrom(original) : newRuleDraft();
    super({ draft, baseline: draft, original, waitingForWifi: false });
  }

  public update = (update: (draft: RuleDraft) => RuleDraft) => {
    const state = this.getState();
    const draft = update(state.draft);
    if (sameValue(draft.wifiNames, state.draft.wifiNames)) {
      this.setState({ ...state, draft });
    } else {
      // Typing a name answers the question that was still open.
      this.stopWaiting();
      this.setState({ ...state, draft, waitingForWifi: false, wifiProblem: undefined });
    }
  };

  /** After a conflict the user has seen the message, so a second save may replace what is stored. */
  public rebase = (policy: LocalNetworkAccess) => {
    const state = this.getState();
    this.setState({
      ...state,
      original: policy.rules.find((rule) => rule.id === state.draft.id),
    });
  };

  public fillConnectedWifi = (wifi?: ConnectedWifi) => {
    this.stopWaiting();
    if (wifi?.type === 'known') {
      this.fill(wifi.wifiName);
      return;
    }
    const state = this.getState();
    const reason = wifi?.reason ?? 'pending';
    // The empty field keeps the rule from being saved for any network by accident.
    const wifiNames = state.draft.wifiNames.length > 0 ? state.draft.wifiNames : [createRow()];
    this.setState({
      ...state,
      draft: { ...state.draft, wifiNames },
      waitingForWifi: canStillAnswer(reason),
      wifiProblem: reason,
    });
    if (canStillAnswer(reason)) {
      this.deadline = setTimeout(this.onDeadline, WIFI_DEADLINE);
    }
  };

  /** Call when the connected Wi-Fi changes. It only matters while waiting for it. */
  public onConnectedWifi = (wifi?: ConnectedWifi) => {
    const state = this.getState();
    if (!state.waitingForWifi || wifi === undefined) {
      return;
    }
    if (wifi.type === 'known') {
      this.stopWaiting();
      this.fill(wifi.wifiName);
    } else if (!canStillAnswer(wifi.reason)) {
      this.stopWaiting();
      this.setState({ ...state, waitingForWifi: false, wifiProblem: wifi.reason });
    }
  };

  public dispose = () => this.stopWaiting();

  // Only explains the delay. A later answer still fills in the name.
  private onDeadline = () => this.setState({ ...this.getState(), wifiProblem: 'timed-out' });

  private stopWaiting() {
    clearTimeout(this.deadline);
  }

  private fill(wifiName: string) {
    const state = this.getState();
    const draft = fillWifiName(state.draft, wifiName);
    this.setState({
      ...state,
      draft: draft ?? state.draft,
      waitingForWifi: false,
      wifiProblem: draft ? undefined : 'too-many-names',
    });
  }
}

function canStillAnswer(reason: WifiUnknownReason): boolean {
  return reason === 'pending' || reason === 'permission-missing';
}

export function isRuleEditorDirty({ draft, baseline }: RuleEditorState): boolean {
  return !sameRuleDraft(draft, baseline);
}
