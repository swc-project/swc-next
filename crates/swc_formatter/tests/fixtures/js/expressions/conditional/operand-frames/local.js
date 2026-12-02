const candidates = [firstCheck && secondCheck && thirdCheck ? accepted : refused];
const fallback = [ready ? accepted : primaryCandidate ?? secondaryCandidate];
