---
name: Delivery
description: tests, commit and push when a demand is done
# Change to ticket-done to run it whenever a ticket is done
# (phx asks first). Others: always, ticket-opened, ticket-cancelled, manual.
when: manual
# Computers where it may run (names from /sync), comma-separated; empty = all.
machines:
---
- $ git status --short
- Run the project's tests (find the command in package.json, Makefile etc.). If any fails, stop and show the error.
- Commit the changes of this demand with a Conventional Commits message that mentions the ticket.
- $ git push
