"""Accounts: users, sign-up, invitations, logins, which user each chat belongs to, and quotas.

Everything lives in data/app.db (SQLite), apart from the library index, which `st index`
rebuilds. Roles:

  owner    runs Theo: sees every work, has no quota, can invite and approve people
  friend   everyone else: sees the works their licences allow others to see, has a quota

A friend's status is "trial" (signed up: the admin page's Free questions in all, then they
wait for the owner's approval) or "approved" (invited, or approved: a daily quota, the owner's
choice per person or the admin page's Questions a day). Sign-up is open only once the owner has set the
answer to the sign-up question (a question only the church would know); the answer is kept in
the settings table here, never in the repository.

Passwords are stored as Argon2 hashes. Invitation and login tokens are random and stored only
as SHA-256 hashes, so a copy of the database can't be used to sign in.

This package's interface is the names below: accounts.create_user(...), accounts.limit(...).
Its modules: db (the User, and connect from theo.store.app), users (accounts and logins), passwords, invitations, signup,
site (what the owner sets on the admin page), events (for the admin page), quotas.
"""

from theo.accounts.db import (AccountError, CODE_ALPHABET, INVITE_DAYS, LOGIN_DAYS, ROLES, STATUSES, User,
                              _hash)
from theo.accounts.site import LIMITS, limit, limits, set_limits, set_setting, setting, site_url
from theo.accounts.users import (PREFS_MAX, PREF_KEYS, adopts_browser_prefs, authenticate, create_user, login, logout,
                                 new_password, owner, prefs, recently_active, set_abroad, set_disabled, set_limit,
                                 set_password, set_prefs, set_status, user_for, username_of, users)
from theo.accounts.events import EVENT_DAYS, EVENT_KINDS, events, record_event, sign_ups_today
from theo.accounts.invitations import accept, invitation, invite
from theo.accounts.signup import DEFAULT_QUESTION, EMAIL, STREET_WORDS, answer_matches, sign_up, signup_question
from theo.accounts.quotas import (allowance, chat_users, daily_limit, forget_chat, people, questions_in, questions_today,
                                  record_chat, trial_questions, use_question)

__all__ = ["AccountError", "CODE_ALPHABET", "DEFAULT_QUESTION", "EMAIL", "EVENT_DAYS", "EVENT_KINDS", "INVITE_DAYS",
           "LIMITS", "LOGIN_DAYS", "PREFS_MAX", "PREF_KEYS", "ROLES", "STATUSES", "STREET_WORDS", "User",
           "_hash", "accept", "adopts_browser_prefs", "allowance", "answer_matches", "authenticate", "chat_users", "forget_chat",
           "create_user", "daily_limit", "events", "invitation", "invite", "limit", "limits", "login",
           "logout", "new_password", "owner", "people", "prefs", "questions_in", "questions_today",
           "recently_active", "record_chat", "record_event", "set_abroad", "set_disabled", "set_limit", "set_limits",
           "set_password", "set_prefs", "set_setting", "set_status", "setting", "sign_up", "sign_ups_today", "signup_question",
           "site_url", "trial_questions", "use_question", "user_for", "username_of", "users"]
