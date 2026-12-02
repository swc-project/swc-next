const sibling = <Panel value={
  // @ts-expect-error
  missing} wrong="value" />;

const nextLine = <Panel value={
  // @ts-expect-error
  missing}
  wrong="value" />;

const child = <Panel>{
  // @ts-expect-error
  missing}<MissingSibling /></Panel>;
