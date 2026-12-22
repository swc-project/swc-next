export function render({
  // @ts-expect-error
  variant = 1,
  size,
}: Props) {}

class Widget {
  update({
    id,
    // @ts-ignore
    label,
  }: Props) {}
}

type Handler = (options: {
  // @ts-expect-error
  key: Missing;
}) => void;

function update({
  name,
  // @ts-expect-error
}: Missing) {}
