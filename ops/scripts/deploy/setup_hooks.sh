#!/bin/bash
# setup_hooks.sh - Configures Git core.hooksPath to use tracked .hooks/

if [ ! -d ".git" ]; then
  echo "Bilgi: .git dizini bulunamadı (bu proje git reposu olmayabilir). Kanca kurulumu atlandı."
  exit 0
fi

if [ ! -d ".hooks" ]; then
  echo "Hata: .hooks dizini bulunamadı."
  exit 1
fi

git config core.hooksPath .hooks
chmod +x .hooks/*
echo "Git kanca yolu '.hooks' olarak yapılandırıldı (core.hooksPath)."
