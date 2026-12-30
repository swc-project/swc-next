import styled from "styled-components";
export function Dialog() {
    return null;
}
export class Panel {
    confirm = <_StyledDialogActionsConfirm/>;
}
Dialog.Actions = {
    Confirm: styled.button``
};
export const first = new Panel(), second = new Panel();
var _StyledDialogActionsConfirm = styled(Dialog.Actions.Confirm)`color:red`;
