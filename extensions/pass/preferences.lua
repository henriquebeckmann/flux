return {
    { name = "clear_after", title = "Clear clipboard after", type = "dropdown", default = "45",
      description = "The copied secret is removed from the clipboard after this time, unless you copied something else meanwhile.",
      options = {
          { title = "15 seconds", value = "15" },
          { title = "30 seconds", value = "30" },
          { title = "45 seconds", value = "45" },
          { title = "60 seconds", value = "60" },
      } },
}
