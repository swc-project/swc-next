import styled from "styled-components";
export function Dialog() { return null; }
export class Panel {
  confirm = <Dialog.Actions.Confirm css="color:red" />;
}
Dialog.Actions = { Confirm: styled.button`` };
export const first = new Panel(), second = new Panel();
