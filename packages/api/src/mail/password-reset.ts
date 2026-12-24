// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: templates/notifications/*/passwordReset.vm as TypeScript.
import type { MailMessage } from './mailer';

const TEXTS: Record<string, { subject: string; digest: string; text: string }> = {
  de: {
    subject: 'Passwort zurücksetzen',
    digest: 'Link zum zurücksetzen des Passwortes',
    text: 'Um das Passwort zurückzusetzen, klicke bitte auf den folgenden Link:',
  },
  el: {
    subject: 'Επαναφορά κωδικού πρόσβασης',
    digest: 'Σύνδεσμος για την επαναφορά του κωδικού πρόσβασης',
    text: 'Για να επαναφέρετε τον κωδικό πρόσβασης, κάντε κλικ στον παρακάτω σύνδεσμο:',
  },
  en: {
    subject: 'Password reset',
    digest: 'Link to reset password',
    text: 'To reset password please click on the following link:',
  },
  es: {
    subject: 'Restablecimiento de contraseña',
    digest: 'Enlace para restablecer contraseña',
    text: 'Para restablecer la contraseña, haga clic en el siguiente enlace:',
  },
  fr: {
    subject: 'Réinitialisation du mot de passe',
    digest: 'Lien pour réinitialiser le mot de passe',
    text: 'Pour réinitialiser le mot de passe, veuillez cliquer sur le lien suivant :',
  },
  it: {
    subject: 'Reimpostazione Password',
    digest: 'Link per reimpostare la password',
    text: 'Per reimpostare la password clicca sul seguente link:',
  },
  pl: {
    subject: 'Reset hasła',
    digest: 'Link do zresetowania hasła',
    text: 'Aby zresetować hasło, kliknij w link:',
  },
  pt_BR: {
    subject: 'Redefinição de senha',
    digest: 'Link para redefinir a senha',
    text: 'Para redefinir sua senha, clique no link abaixo:',
  },
  ru: {
    subject: 'Сброс пароля',
    digest: 'Ссылка для сброса пароля',
    text: 'Чтобы сбросить пароль, пожалуйста, перейдите по следующей ссылке:',
  },
  tr: {
    subject: 'Şifre Sıfırlama ve Oluşturma',
    digest: 'Şifre Sıfırlama Linki',
    text: 'Lütfen yeni şifrenizi belirlemek için aşağıdaki linke tıklayınız:',
  },
};

export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (char) => `&#${char.charCodeAt(0)};`);
}

export function passwordResetMail(
  options: { to: string; language: string | null; webUrl: string; token: string },
): MailMessage {
  const { subject, digest, text } = TEXTS[options.language ?? 'en'] ?? TEXTS.en!;
  const link = `${options.webUrl}/reset-password?token=${options.token}`;
  return {
    to: options.to,
    subject,
    text: `${digest}: ${link}`,
    html: '<!DOCTYPE html>\n<html>\n<body>\n'
      + `${escapeHtml(text)}<br>\n<a href="${escapeHtml(link)}">${escapeHtml(link)}</a><br>\n</body>\n</html>\n`,
  };
}
