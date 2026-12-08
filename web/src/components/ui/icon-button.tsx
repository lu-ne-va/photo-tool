import type { ComponentProps } from "react"
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"

function IconButton({
  label,
  children,
  delay = 400,
  side = "top",
  ...props
}: ComponentProps<typeof Button> & {
  label: string
  delay?: number
  side?: "top" | "bottom" | "left" | "right"
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        delay={delay}
        render={<Button aria-label={label} {...props} />}
      >
        {children}
      </TooltipTrigger>
      <TooltipContent side={side}>{label}</TooltipContent>
    </Tooltip>
  )
}

export { IconButton }
