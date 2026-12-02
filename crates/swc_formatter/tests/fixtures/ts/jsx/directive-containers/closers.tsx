const child = <Panel>{
  // @ts-expect-error
  missing}</Panel>;

const attribute = <Panel value={
  // @ts-ignore
  missing} />;

const plain = <Panel value={
  // ordinary
  value} />;

const separate = <Panel>{
  // @ts-expect-error
  missing
}</Panel>;
