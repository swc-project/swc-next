import styled from "styled-components";
class Panel {
  [key(<span css="color:red" />)] = <Later css="color:blue" />;
  static preview = <strong css="color:green" />;
}
export const Later = styled.div``, example = new Panel();
