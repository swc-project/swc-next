const declared = (
  // @ts-expect-error
  <Panel value="bad" {...props}>
    {children} text
  </Panel>
);

assigned =
  /* @ts-ignore */
  <Panel value="bad" {...props}>
    {children} text
  </Panel>;

const arrow = () => (
  // @ts-ignore
  <Panel value="bad" {...props}>
    {children} text
  </Panel>
);

export default (
  // @ts-expect-error
  <Panel value="bad" {...props}>
    {children} text
  </Panel>
);
