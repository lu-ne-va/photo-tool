import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"

type DeleteDialogProps = {
  open: boolean
  fileCount: number
  byteCount: number
  onConfirm: () => void
  onCancel: () => void
}

export function DeleteDialog({ open, fileCount, byteCount, onConfirm, onCancel }: DeleteDialogProps) {
  const message = `Move ${fileCount} files (${byteCount} bytes) to the Trash?`
  return (
    <Dialog open={open} onOpenChange={(next) => { if (!next) onCancel() }}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{message}</DialogTitle>
          <DialogDescription>Checked copies leave the group. Unchecked copies stay where they are.</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onCancel}>
            Cancel
          </Button>
          <Button type="button" onClick={onConfirm}>
            Move to Trash
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
