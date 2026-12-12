// eslint-disable-next-line
const items = readdir(dir).filter(name=>name.ok)
    .map(name=>name.id);
