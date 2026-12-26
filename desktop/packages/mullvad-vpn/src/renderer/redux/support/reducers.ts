import { ReduxAction } from '../store';

export interface ISupportReduxState {
  message: string;
}

const initialState: ISupportReduxState = {
  message: '',
};

export default function (
  state: ISupportReduxState = initialState,
  action: ReduxAction,
): ISupportReduxState {
  switch (action.type) {
    case 'SAVE_REPORT_FORM':
      return {
        ...state,
        message: action.form.message,
      };

    default:
      return state;
  }
}
