import _styled from "styled-components";
import React from "react";
let preview = <_StyledDiv/>;
if (enabled) {
    const Button = getButton();
    preview = <_StyledButton/>;
}
var _StyledButton = _styled(Button).withConfig({
    displayName: "code___StyledButton",
    componentId: "sc-1c8c3e70-0"
})([
    `color:blue`
]);
var _StyledDiv = _styled("div").withConfig({
    displayName: "code___StyledDiv",
    componentId: "sc-1c8c3e70-1"
})([
    `color:red`
]);
