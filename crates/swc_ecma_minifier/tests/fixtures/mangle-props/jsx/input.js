export function read() {
  const Inner = (props) => props.longProp;
  return <Inner longProp={1} />;
}
export const destructure = ({ destructured }) => destructured;
export const supply = () => <Comp destructured={2} />;
export const widgets = { Widget: () => "w", localOnly: 3 };
export const element = () => <widgets.Widget className="x" data-foo={widgets.localOnly} />;
export const Lang = (props) => props["xml:lang"];
export const lang = () => <Lang xml:lang="en" />;
