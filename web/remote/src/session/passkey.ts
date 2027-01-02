import type { Session } from "#app/session/Session.ts";

/** An error with a text for the person. */
export class Told extends Error {}

/** The Mac does not know this passkey or this code. */
const REFUSED = 403;

async function auth(session: Session, body: unknown) {
  const response = await session.post("/auth", body);

  if (response.status === REFUSED) {
    session.forget();
  }

  if (!response.ok) {
    throw new Error("refused");
  }

  return response.json();
}

export async function signIn(session: Session) {
  const start = await auth(session, "login");
  const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(start.publicKey);
  await auth(session, { verify: await answered(navigator.credentials.get({ publicKey })) });

  if ((await session.check()) !== "in") {
    throw new Error("not signed in");
  }
}

/** `started` runs once the Mac has taken the code. */
export async function pair(session: Session, code: string, started: () => void) {
  const start = await auth(session, { pair: code });
  started();

  try {
    const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(start.publicKey);
    await auth(session, { register: await answered(navigator.credentials.create({ publicKey })) });
  } catch {
    throw new Told("Could not pair. This code is used up. The Mac shows how to get a new one.");
  }
}

export async function signOut(session: Session) {
  const response = await session.post("/signout", null);

  if (!response.ok) {
    throw new Error("refused");
  }

  session.end();
}

async function answered(prompt: Promise<Credential | null>) {
  const credential = await prompt;

  if (!(credential instanceof PublicKeyCredential)) {
    throw new TypeError("no passkey");
  }

  return credential.toJSON();
}
