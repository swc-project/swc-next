import styled from "styled-components";
export class Panel {
    fallback = (_StyledPlaceholder || _initStyled(), <_StyledPlaceholder/>);
}
const Placeholder = styled.span.withConfig({
    displayName: "code__Placeholder",
    componentId: "sc-1a56c6df-0"
})([
    ``
]);
function _initStyled() {
    _StyledPlaceholder = styled(Placeholder).withConfig({
        displayName: "code___StyledPlaceholder",
        componentId: "sc-1a56c6df-1"
    })([`color:red`]);
}
var _StyledPlaceholder;
