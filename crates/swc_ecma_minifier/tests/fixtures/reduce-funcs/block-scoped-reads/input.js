export function letRead(x) {
    {
        let local = x + 1;
        var read = () => local;
    }
    return read();
}
export function constRead(x) {
    {
        const local = x + 1;
        var read = () => local;
    }
    return read();
}
export function classRead(x) {
    {
        class C {}
        var read = () => C;
    }
    return read();
}
export function keptBranch(x) {
    if (true) {
        let local = x + 1;
        var read = () => local;
    }
    return read();
}
export function unread(x) {
    {
        let local = x + 1;
        console.log(local);
        var read = () => x;
    }
    return read();
}
export function useInBlock(x) {
    {
        let local = x + 1;
        var read = () => local;
        return read();
    }
}
export function constantRead() {
    {
        const level = 42;
        var read = () => level;
    }
    return read;
}
