const captures = new WeakMap();

// Each (index, name) pair maps a numbered match to a property. Alternatives
// with the same name contribute only the capture that participated.
function groups(result, names) {
  const values = Object.create(null);
  for (let i = 0; i < names.length; i += 2) {
    const name = names[i + 1];
    if (values[name] === undefined) values[name] = result[names[i]];
  }
  return values;
}

export class _named_regexp extends RegExp {
  constructor(pattern, flags, names, source) {
    super(pattern, flags);
    // matchAll and split use the species constructor to copy the pattern.
    captures.set(this, names ? { names, source } : captures.get(pattern));
  }

  get source() {
    const info = captures.get(this);
    return info && info.source !== undefined ? info.source : super.source;
  }

  exec(input) {
    const match = super.exec(input);
    const info = captures.get(this);
    if (match && info) {
      match.groups = groups(match, info.names);
      if (match.indices) match.indices.groups = groups(match.indices, info.names);
    }
    return match;
  }

  [Symbol.replace](input, replacement) {
    const info = captures.get(this);
    if (!info) return super[Symbol.replace](input, replacement);
    const callback = typeof replacement === "function";
    if (!callback) {
      input = `${input}`;
      replacement = `${replacement}`;
      if (!replacement.includes("$<")) return super[Symbol.replace](input, replacement);
    }
    return super[Symbol.replace](input, (...args) => {
      // Engines without named captures end the argument list with the input.
      if (typeof args[args.length - 1] !== "object") args.push(groups(args, info.names));
      return callback ? Reflect.apply(replacement, undefined, args) : substitute(replacement, args);
    });
  }
}

// Translating $<name> to $1 would misread $$<name> and $<name>2. Consume
// substitution tokens once so capture text never becomes part of the template.
function substitute(template, args) {
  const count = args.length - 3;
  const offset = args[count];
  const input = args[count + 1];
  const named = args[count + 2];
  let output = "";
  let copied = 0;
  let hasEnd = true;
  for (let i = 0; i < template.length; ) {
    const start = template.indexOf("$", i);
    if (start === -1) break;
    i = start + 1;
    const token = template[i];
    let value;
    if (token === "$") value = "$";
    else if (token === "&") value = args[0];
    else if (token === "`") value = input.slice(0, offset);
    else if (token === "'") value = input.slice(offset + args[0].length);
    else if (token === "<") {
      if (!hasEnd) continue;
      const end = template.indexOf(">", i + 1);
      if (end === -1) {
        hasEnd = false;
        continue;
      }
      value = named[template.slice(i + 1, end)];
      i = end;
    } else {
      let index = template.charCodeAt(i) - 48;
      if (!(index >= 0 && index <= 9)) continue;
      const digit = template.charCodeAt(i + 1) - 48;
      const pair = index * 10 + digit;
      if (digit >= 0 && digit <= 9 && pair > 0 && pair < count) {
        index = pair;
        i++;
      }
      if (index === 0 || index >= count) continue;
      value = args[index];
    }
    output += template.slice(copied, start) + (value === undefined ? "" : value);
    copied = ++i;
  }
  return output + template.slice(copied);
}
