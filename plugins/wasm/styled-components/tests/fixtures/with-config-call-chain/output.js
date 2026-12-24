import styled from "styled-components";
const options = {
    shouldForwardProp: (key)=>key !== "hidden"
};
export const Direct = styled.button.withConfig(options)({});
export const Button = styled.button.withConfig(options).attrs({
    type: "button"
}).withConfig({
    displayName: "code__Button",
    componentId: "sc-19b5c535-0"
})({
    color: "red"
});
export const Next = styled.div.withConfig({
    displayName: "code__Next",
    componentId: "sc-19b5c535-1"
})([
    ``
]);
