import React from "react";

let preview = <div css="color:red" />;
if (enabled) {
  const Button = getButton();
  preview = <Button css="color:blue" />;
}
