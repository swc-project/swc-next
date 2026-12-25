import styled from "styled-components";
var _StyledSpan = styled("span")`color:red`;
var _StyledStrong = styled("strong")`color:green`;
class Panel {
  [key(<_StyledSpan />)] = (_StyledLater || _initStyled(), <_StyledLater />);
  static preview = <_StyledStrong />;
}
export const Later = styled.div``, example = new Panel();
function _initStyled() { _StyledLater = styled(Later)`color:blue`; }
var _StyledLater;
