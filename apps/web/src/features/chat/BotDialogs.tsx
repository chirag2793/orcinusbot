import * as React from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { lookOf, type BotLook } from "../../avatars/botLook";
import { Button, ConfirmDialog, Input, Textarea } from "../../components/ui";
import { AvatarPicker } from "./AvatarPicker";
import { BotAvatar } from "./BotAvatar";
import { DEFAULT_MODEL, getBotModel, useWorkspace } from "./workspace";

const NAME_LIMIT = 32;

function BotForm({ mode }: { readonly mode: "create" | "configure" }): React.ReactElement {
  const intl = useIntl();
  const { selectedBot, createBot, updateBot, setDialog, errorMessage } = useWorkspace();
  const editing = mode === "configure" ? selectedBot : null;
  const [name, setName] = React.useState(editing?.name ?? "");
  const [model, setModel] = React.useState(editing ? getBotModel(editing) : "");
  const rawPrompt = editing?.config["system_prompt"];
  const [prompt, setPrompt] = React.useState(typeof rawPrompt === "string" ? rawPrompt : "");
  const [busy, setBusy] = React.useState(false);
  const [look, setLook] = React.useState<BotLook>(() =>
    editing ? lookOf(editing.name, editing.config) : { shape: "fin", color: "tide" },
  );

  const submit = async (event: React.SyntheticEvent): Promise<void> => {
    event.preventDefault();
    if (!name.trim()) {
      return;
    }
    setBusy(true);
    const save = editing ? updateBot : createBot;
    await save(name.trim(), model.trim(), prompt.trim(), look);
    setBusy(false);
  };

  return (
    <form className="stack" onSubmit={(e) => void submit(e)}>
      <div className="bot-dialog__hero">
        <BotAvatar name={name} config={{ avatar: look }} size={112} />
        <svg viewBox="0 0 100 10" preserveAspectRatio="none" aria-hidden="true">
          <path d="M0 5 Q15 0 35 5 T70 5 T100 4 V10 H0Z" />
        </svg>
      </div>
      {errorMessage ? <p role="alert">{errorMessage}</p> : null}
      <Input
        label={intl.formatMessage(
          editing
            ? { id: "bots.editNameLabel", defaultMessage: "Edit bot name" }
            : { id: "bots.nameLabel", defaultMessage: "Bot name" },
        )}
        value={name}
        onChange={(e) => {
          setName(e.target.value);
        }}
        required
        maxLength={NAME_LIMIT}
        hint={`${String(name.length)} / ${String(NAME_LIMIT)}`}
      />
      <AvatarPicker look={look} onChange={setLook} />
      <Input
        label={intl.formatMessage(
          editing
            ? { id: "bots.editModelLabel", defaultMessage: "Edit primary model" }
            : { id: "bots.modelLabel", defaultMessage: "Primary model" },
        )}
        value={model}
        placeholder={DEFAULT_MODEL}
        onChange={(e) => {
          setModel(e.target.value);
        }}
      />
      <Textarea
        label={intl.formatMessage(
          editing
            ? { id: "bots.editSystemPromptLabel", defaultMessage: "Edit system instructions" }
            : { id: "bots.systemPromptLabel", defaultMessage: "System instructions" },
        )}
        value={prompt}
        onChange={(e) => {
          setPrompt(e.target.value);
        }}
      />
      <p className="bot-dialog__note">
        <FormattedMessage
          id="bots.avatarMoodNote"
          defaultMessage="The avatar changes mood as your bot works."
        />
      </p>
      <div className="cluster" style={{ justifyContent: "space-between" }}>
        {editing ? (
          <Button
            variant="danger"
            onClick={() => {
              setDialog("delete");
            }}
          >
            <FormattedMessage id="bots.delete" defaultMessage="Delete bot" />
          </Button>
        ) : (
          <span />
        )}
        <div className="cluster">
          <Button
            variant="ghost"
            onClick={() => {
              setDialog(null);
            }}
          >
            <FormattedMessage id="common.cancel" defaultMessage="Cancel" />
          </Button>
          <Button type="submit" variant="primary" disabled={busy}>
            {editing ? (
              <FormattedMessage id="bots.updateBot" defaultMessage="Update bot" />
            ) : (
              <FormattedMessage id="bots.create" defaultMessage="Create bot" />
            )}
          </Button>
        </div>
      </div>
    </form>
  );
}

export function BotDialogs(): React.ReactElement {
  const intl = useIntl();
  const { dialog, setDialog, selectedBot, deleteBot } = useWorkspace();
  const formMode = dialog === "create" || dialog === "configure" ? dialog : null;

  return (
    <>
      <Dialog.Root
        open={formMode !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDialog(null);
          }
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="ui-dialog-overlay" />
          <Dialog.Content className="ui-dialog-content bot-dialog" aria-describedby={undefined}>
            <Dialog.Title className="ui-dialog-title">
              {formMode === "configure" ? (
                <FormattedMessage id="bots.configure" defaultMessage="Configure bot" />
              ) : (
                <FormattedMessage id="bots.create" defaultMessage="Create bot" />
              )}
            </Dialog.Title>
            <Dialog.Close
              className="icon-button bot-dialog__close"
              aria-label={intl.formatMessage({ id: "common.close", defaultMessage: "Close" })}
            >
              <X size={18} aria-hidden="true" />
            </Dialog.Close>
            {formMode ? <BotForm mode={formMode} /> : null}
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>

      <ConfirmDialog
        open={dialog === "delete"}
        onOpenChange={(open) => {
          if (!open) {
            setDialog(null);
          }
        }}
        title={intl.formatMessage({ id: "bots.deleteConfirmTitle", defaultMessage: "Delete bot" })}
        description={intl.formatMessage(
          {
            id: "bots.deleteConfirmDescription",
            defaultMessage:
              "Are you sure you want to delete or archive {name}? This action will be recorded in the audit log.",
          },
          { name: selectedBot?.name ?? "" },
        )}
        confirmVariant="danger"
        onConfirm={deleteBot}
      />
    </>
  );
}
