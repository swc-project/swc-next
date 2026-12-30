import styled from "styled-components";

export const Dynamic = styled.div.withConfig(getOptions())``;
export const Named = styled.div.withConfig({ displayName: "manual" })``;
export const Quoted = styled.div.withConfig({ "componentId": "manual" })``;
export const Next = styled.div``;
