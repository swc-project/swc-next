import * as React from "react";

export function useClickHandler() {
    const [, setCount] = React.useState(0);
    function handleClick(this: HTMLElement) {
        setCount(count => count + 1);
    }
    return handleClick;
}
