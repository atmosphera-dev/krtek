import {
  ImportConfirmation,
  ImportConfirmResult,
  ImportError,
  ImportPreview,
  ImportPreviewResult,
  ImportSource,
  LocalNetworkAccess,
} from '../../../../shared/private-networks/types';
import { Observable } from './observable';
import { initialRanges, rangesProblem } from './ranges';
import { createRow, Row, rowTexts } from './rows';
import { sameValue } from './same-value';
import {
  initialSplitDnsDraft,
  previewedTunnel,
  SplitDnsDraft,
  splitDnsDraftFrom,
  splitDnsForImport,
} from './split-dns-draft';
import { EditorProblem } from './texts';

export interface ImportState {
  previewing: boolean;
  saving: boolean;
  /** Present once the daemon has read the configuration, which opens the review page. */
  preview?: ImportPreview;
  ranges: Row[];
  useSplitDns: boolean;
  splitDns?: SplitDnsDraft;
  failure?: ImportError;
}

export interface ImportCalls {
  previewImport(source: ImportSource): Promise<ImportPreviewResult>;
  confirmImport(confirmation: ImportConfirmation): Promise<ImportConfirmResult>;
  cancelImport(draftId: string): Promise<void>;
}

const initialState: ImportState = {
  previewing: false,
  saving: false,
  ranges: [],
  useSplitDns: false,
};

/**
 * One import, from reading the configuration to saving or cancelling. What the user pasted or
 * typed only passes through `preview`; it is never part of the state. The daemon holds the keys
 * until the import is confirmed or cancelled, so a draft is always released.
 */
export class ImportSession extends Observable<ImportState> {
  private attempt = 0;
  private confirmation?: Promise<unknown>;

  public constructor(private calls: ImportCalls) {
    super(initialState);
  }

  public preview = async (source: ImportSource): Promise<void> => {
    const { previewing, saving, preview } = this.getState();
    if (previewing || saving || preview) {
      return;
    }
    const attempt = ++this.attempt;
    this.setState({ ...initialState, previewing: true });
    const result = await this.calls
      .previewImport(source)
      .catch((): ImportPreviewResult => ({ type: 'error', error: 'unexpected' }));
    if (attempt !== this.attempt) {
      if (result.type === 'success') {
        this.release(result.value.draftId);
      }
    } else if (result.type === 'error') {
      this.setState({ ...initialState, failure: result.error });
    } else {
      const ranges = initialRanges(result.value).map(createRow);
      this.setState({ ...initialState, preview: result.value, ranges });
    }
  };

  /** Resolves to false if no file was chosen, or if the user left while choosing. */
  public previewFile = async (chooseFile: () => Promise<string | undefined>): Promise<boolean> => {
    const attempt = this.attempt;
    const path = await chooseFile();
    if (path === undefined || attempt !== this.attempt) {
      return false;
    }
    await this.preview({ type: 'file', path });
    return true;
  };

  public setRanges = (ranges: Row[]) => this.edit({ ranges });

  /** Turning it off keeps what was filled in, for turning it on again. */
  public setUseSplitDns = (useSplitDns: boolean, policy: LocalNetworkAccess) => {
    const { preview, splitDns } = this.getState();
    if (preview && policy.supportsSplitDnsPaths) {
      const domains = splitDnsDraftFrom(policy.splitDns).domains;
      const initial = { ...initialSplitDnsDraft(policy, previewedTunnel(preview)), domains };
      this.edit({ useSplitDns, splitDns: splitDns ?? (useSplitDns ? initial : undefined) });
    }
  };

  public updateSplitDns = (update: (draft: SplitDnsDraft) => SplitDnsDraft) => {
    const { useSplitDns, splitDns } = this.getState();
    if (useSplitDns && splitDns) {
      this.edit({ splitDns: update(splitDns) });
    }
  };

  /** Resolves to true once the tunnel is saved. */
  public confirm = async (policy: LocalNetworkAccess): Promise<boolean> => {
    const state = this.getState();
    if (!canSaveImport(state, policy)) {
      return false;
    }
    const attempt = this.attempt;
    this.setState({ ...state, saving: true, failure: undefined });
    const confirmation = this.calls
      .confirmImport(importConfirmation(state, policy))
      .catch((): ImportConfirmResult => ({ type: 'error', error: 'unexpected' }));
    this.confirmation = confirmation;
    const result = await confirmation;
    if (attempt === this.attempt) {
      this.setState(
        result.type === 'success'
          ? initialState
          : { ...state, saving: false, failure: result.error },
      );
    }
    return result.type === 'success';
  };

  /** Leaves the import. Safe to call at any time, also when nothing was started. */
  public cancel = () => {
    const { preview } = this.getState();
    this.attempt += 1;
    this.setState(initialState);
    if (preview) {
      this.release(preview.draftId);
    }
  };

  private edit(change: Partial<ImportState>) {
    const state = this.getState();
    if (state.preview && !state.saving) {
      this.setState({ ...state, ...change });
    }
  }

  private release(draftId: string) {
    const release = async () => {
      // A cancel must not overtake a confirmation that is on its way.
      await this.confirmation;
      await this.calls.cancelImport(draftId);
    };
    // Without a daemon there is no draft left to release.
    release().catch(() => undefined);
  }
}

/** The first thing to correct on the review page. */
export function importProblem(
  state: ImportState,
  policy: LocalNetworkAccess,
): EditorProblem | undefined {
  const problem = rangesProblem(rowTexts(state.ranges), policy);
  const splitDns = importSplitDns(state, policy);
  return problem ?? (state.useSplitDns && !splitDns ? 'split-dns-incomplete' : undefined);
}

export function canSaveImport(state: ImportState, policy: LocalNetworkAccess): boolean {
  const { preview, saving, failure } = state;
  // After these the daemon has dropped the draft, so only a new import can work.
  const isGone = failure === 'preview-expired' || failure === 'policy-changed';
  return preview !== undefined && !saving && !isGone && importProblem(state, policy) === undefined;
}

function importSplitDns(
  { preview, useSplitDns, splitDns }: ImportState,
  policy: LocalNetworkAccess,
) {
  return preview && useSplitDns && splitDns && policy.supportsSplitDnsPaths
    ? splitDnsForImport(splitDns, policy.rules, preview)
    : undefined;
}

function importConfirmation(state: ImportState, policy: LocalNetworkAccess): ImportConfirmation {
  const ranges = rowTexts(state.ranges);
  return {
    draftId: state.preview!.draftId,
    routedPrefixes: sameValue(ranges, state.preview!.routedPrefixes) ? undefined : ranges,
    splitDns: importSplitDns(state, policy),
  };
}
