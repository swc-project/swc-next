// @ts-ignore
function render({
  variant,
  size,
}: Props) {}

// @ts-ignore
function assertComponent({
  // @ts-ignore
  instance,
  expectedMsg = "Hello!",
}) {}

// @ts-expect-error
const preview = (
  { variant, size }: Props,
) => null;

function update({
  name,
  // @ts-expect-error
}: Missing,
) {}

function read(
  // @ts-ignore
  { value }: Props,
) {}
