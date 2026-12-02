const value = (
  // @ts-expect-error
  <Panel value="bad">
    {missingChild}
  </Panel>
);

const short = (
  // @ts-ignore
  <Panel value="bad" />
);
