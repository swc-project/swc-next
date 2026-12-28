export default function Toggle({
  inline,
  label,
  checked,
  onChange,
  disabled,
  hint,
}: {
  inline?: boolean;
  label: string;
  checked: boolean;
  onChange: (value: boolean) => void;
  disabled?: boolean;
  hint?: string;
}) {
  return (
    <label
      className={`flex items-center ${inline ? "flex-row-reverse gap-1.5 whitespace-nowrap" : "min-h-10 justify-between gap-2 text-sm/[21px] max-[720px]:gap-3"} ${disabled ? "cursor-default text-subtle" : "cursor-pointer"}`}
      title={hint}
    >
      <span>{label}</span>
      <input
        className="relative m-0 h-4.5 w-7.5 shrink-0 cursor-[inherit] appearance-none rounded-full border border-border bg-hover transition-colors before:absolute before:top-0.5 before:left-0.5 before:size-3 before:rounded-full before:bg-muted before:transition-transform before:content-[''] checked:border-ring checked:bg-ring checked:before:translate-x-3 checked:before:bg-white disabled:opacity-30 motion-reduce:transition-none motion-reduce:before:transition-none"
        type="checkbox"
        role="switch"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
        disabled={disabled}
      />
    </label>
  );
}
