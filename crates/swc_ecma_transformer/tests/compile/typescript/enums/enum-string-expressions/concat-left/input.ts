import { suffix } from "dep";
export enum E {
  A = "fixed",
  B = ("" + suffix),
}
