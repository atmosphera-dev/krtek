export interface IProblemReportForm {
  message: string;
}

export interface IKeepReportFormAction {
  type: 'SAVE_REPORT_FORM';
  form: IProblemReportForm;
}

export type SupportAction = IKeepReportFormAction;

function saveReportForm(form: IProblemReportForm): IKeepReportFormAction {
  return {
    type: 'SAVE_REPORT_FORM',
    form,
  };
}

export default { saveReportForm };
